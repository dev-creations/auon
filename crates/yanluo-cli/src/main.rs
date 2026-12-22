use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use yanluo_engine::{
    analyze_and_check, analyze_and_check_with_options, ci_report, coverage, docgen, driver_runner,
    history::HistoryStore, snapshot_store, verify_project_with_options, verify_runtime_trace_file,
    workbench, DriverSelection, FullCheckResult, RunOptions,
};
use yanluo_ir::Severity;

#[derive(Parser)]
#[command(
    name = "yanluo",
    version,
    about = "Yanluo — JSDoc Contracts, Model Checker & Deterministic Next.js Code-UI Driver"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Analyzes TS/TSX + JSDoc contracts and checks spec consistency & static UI coverage
    Check {
        /// Path to the target project
        project: PathBuf,
        /// Optional external contract overlay file(s) (non-invasive)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Also verify against saved yanluo.snapshot.json
        #[arg(long)]
        snapshot: bool,
        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Scans a project (even without annotations) for pages, API routes, client components & effects
    Discover {
        /// Path to the target project
        project: PathBuf,
        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Creates or compares the semantic contract snapshot (yanluo.snapshot.json)
    Snapshot {
        /// Path to the target project
        project: PathBuf,
        /// Optional external contract overlay file(s)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Write or update yanluo.snapshot.json
        #[arg(long)]
        update: bool,
    },
    /// Full end-to-end verification: Model Check + Static UI + Code-UI / HTTP / Browser / External Driver
    Verify {
        /// Path to the target project
        project: PathBuf,
        /// Driver selection: code-ui | http | browser | external | all
        #[arg(long, default_value = "code-ui")]
        driver: String,
        /// Base URL of the running application (for `--driver http`, `browser`, or `all`)
        #[arg(long)]
        base_url: Option<String>,
        /// Command for an external `yanluo-driver-v1` JSON-RPC driver (e.g. Unity bridge)
        #[arg(long)]
        external_driver: Option<String>,
        /// Optional external contract overlay file(s) (non-invasive)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Optional component filter (e.g. --component NewsLetterForm)
        #[arg(long = "component")]
        components: Vec<String>,
        /// Targeted browser route filter (e.g. --only-route /en/dashboard)
        #[arg(long = "only-route")]
        only_routes: Vec<String>,
        /// Targeted browser story ID filter (e.g. --only-story story_us_001)
        #[arg(long = "only-story")]
        only_stories: Vec<String>,
        /// Also verify against yanluo.snapshot.json
        #[arg(long)]
        snapshot: bool,
        /// CI/CD mode: compact output, strict exit code (0/1), and automatic $GITHUB_STEP_SUMMARY
        #[arg(long)]
        ci: bool,
        /// Write standards-compliant JUnit XML (for GitHub Actions / GitLab CI / Jenkins)
        #[arg(long)]
        junit: Option<PathBuf>,
        /// Write a Markdown CI summary (GitHub Step Summary format)
        #[arg(long)]
        summary: Option<PathBuf>,
        /// Write the full JSON report to a file
        #[arg(long = "json-report")]
        json_report: Option<PathBuf>,
        /// Machine-readable JSON output on stdout
        #[arg(long)]
        json: bool,
    },
    /// Verifies real runtime traces (JSONL with flow_id) against invariants & @assumes (ENVIRONMENT_DRIFT vs. RUNTIME_BUG)
    Trace {
        /// Path to the target project
        project: PathBuf,
        /// Path to the JSONL trace file
        #[arg(long)]
        input: PathBuf,
        /// Optional external contract overlay file(s)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Export minimal repro scenarios for detected RUNTIME_BUGs as JSON
        #[arg(long)]
        export_repro: Option<PathBuf>,
        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Launches the interactive Branch Workbench (deterministic web app in the browser)
    Workbench {
        /// Path to the target project
        project: PathBuf,
        /// Optional external contract overlay file(s) (non-invasive)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Optional component filter (e.g. --component LoginForm)
        #[arg(long = "component")]
        components: Vec<String>,
        /// Local HTTP port
        #[arg(long, default_value_t = 4173)]
        port: u16,
    },
    /// Generates living, verified product documentation (Markdown or HTML) including the latest SQLite check status
    Docs {
        /// Path to the target project
        project: PathBuf,
        /// Optional external contract overlay file(s)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Output format: md | html
        #[arg(long, default_value = "md")]
        format: String,
        /// Optional output file path (otherwise printed to stdout)
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        Commands::Check {
            project,
            overlays,
            snapshot,
            json,
        } => match analyze_and_check_with_options(
            &project,
            &RunOptions {
                overlays,
                enforce_snapshot: snapshot,
                ..Default::default()
            },
        ) {
            Ok(res) => {
                if json {
                    println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
                } else {
                    print_report(&res);
                }
                if res.overall_passed {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                }
            }
            Err(e) => {
                eprintln!("Error: {e}");
                ExitCode::from(2)
            }
        },

        Commands::Discover { project, json } => match analyze_and_check(&project, false) {
            Ok(res) => {
                if json {
                    println!("{}", serde_json::to_string_pretty(&res.spec).unwrap_or_default());
                } else {
                    print_discovery_report(&res);
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                ExitCode::from(2)
            }
        },

        Commands::Snapshot {
            project,
            overlays,
            update,
        } => match analyze_and_check_with_options(
            &project,
            &RunOptions {
                overlays,
                ..Default::default()
            },
        ) {
            Ok(res) => {
                if update {
                    match snapshot_store::save_snapshot(&project, &res.snapshot) {
                        Ok(path) => {
                            println!(
                                "Contract snapshot saved: {} (hash: {})",
                                path.display(),
                                &res.snapshot.hash[..12]
                            );
                            ExitCode::SUCCESS
                        }
                        Err(e) => {
                            eprintln!("Failed to save snapshot: {e}");
                            ExitCode::from(2)
                        }
                    }
                } else if let Some(diff) = res.snapshot_diff {
                    if diff.identical {
                        println!(
                            "Contract snapshot is up to date (hash: {}).",
                            &diff.current_hash[..12]
                        );
                        ExitCode::SUCCESS
                    } else {
                        println!(
                            "SNAPSHOT_DRIFT detected ({} -> {}):",
                            &diff.previous_hash[..12],
                            &diff.current_hash[..12]
                        );
                        for ch in &diff.changes {
                            println!("  - [{}] {} — {}", ch.kind, ch.target, ch.detail);
                        }
                        ExitCode::from(1)
                    }
                } else {
                    println!("No yanluo.snapshot.json exists yet. Use `--update` to create one.");
                    ExitCode::from(1)
                }
            }
            Err(e) => {
                eprintln!("Error: {e}");
                ExitCode::from(2)
            }
        },

        Commands::Verify {
            project,
            driver,
            base_url,
            external_driver,
            overlays,
            components,
            only_routes,
            only_stories,
            snapshot,
            ci,
            junit,
            summary,
            json_report,
            json,
        } => {
            let driver_sel = match driver.to_lowercase().as_str() {
                "code-ui" | "ui" => DriverSelection::CodeUi,
                "http" | "api" | "curl" => DriverSelection::Http,
                "browser" | "e2e" => DriverSelection::Browser,
                "external" | "rpc" => DriverSelection::External,
                "all" => DriverSelection::All,
                other => {
                    eprintln!(
                        "Unknown driver `{other}`. Allowed: code-ui | http | browser | external | all"
                    );
                    return ExitCode::from(2);
                }
            };
            let runtime_dir = driver_runner::resolve_runtime_dir();
            let opts = RunOptions {
                overlays,
                components,
                enforce_snapshot: snapshot,
                driver: driver_sel,
                base_url,
                external_driver_cmd: external_driver,
                only_browser_routes: only_routes,
                only_browser_story_ids: only_stories,
                ..Default::default()
            };
            let started = Instant::now();
            match verify_project_with_options(&project, &runtime_dir, &opts) {
                Ok(res) => {
                    let duration_ms = started.elapsed().as_millis() as u64;

                    if let Some(junit_path) = junit {
                        if let Some(parent) = junit_path.parent() {
                            if !parent.as_os_str().is_empty() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                        }
                        let xml = ci_report::generate_junit_xml(&res);
                        if let Err(e) = std::fs::write(&junit_path, xml) {
                            eprintln!("Failed to write JUnit XML ({}): {e}", junit_path.display());
                            return ExitCode::from(2);
                        }
                        if ci {
                            eprintln!("[CI] JUnit report written: {}", junit_path.display());
                        }
                    }

                    let need_summary = summary.is_some()
                        || (ci
                            && std::env::var("GITHUB_STEP_SUMMARY")
                                .map(|v| !v.trim().is_empty())
                                .unwrap_or(false));
                    if need_summary {
                        let md_summary = ci_report::generate_github_summary(&res, duration_ms);
                        if let Some(summary_path) = summary {
                            if let Some(parent) = summary_path.parent() {
                                if !parent.as_os_str().is_empty() {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                            }
                            if let Err(e) = std::fs::write(&summary_path, &md_summary) {
                                eprintln!(
                                    "Failed to write summary file ({}): {e}",
                                    summary_path.display()
                                );
                                return ExitCode::from(2);
                            }
                            if ci {
                                eprintln!(
                                    "[CI] Markdown summary written: {}",
                                    summary_path.display()
                                );
                            }
                        }
                        if ci {
                            if let Ok(gh_path) = std::env::var("GITHUB_STEP_SUMMARY") {
                                if !gh_path.trim().is_empty() {
                                    if let Ok(mut f) = std::fs::OpenOptions::new()
                                        .create(true)
                                        .append(true)
                                        .open(&gh_path)
                                    {
                                        let _ = writeln!(f, "\n{md_summary}");
                                    }
                                }
                            }
                        }
                    }

                    if let Some(json_path) = json_report {
                        if let Some(parent) = json_path.parent() {
                            if !parent.as_os_str().is_empty() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                        }
                        let raw = serde_json::to_string_pretty(&res).unwrap_or_default();
                        if let Err(e) = std::fs::write(&json_path, raw) {
                            eprintln!(
                                "Failed to write JSON report ({}): {e}",
                                json_path.display()
                            );
                            return ExitCode::from(2);
                        }
                    }

                    if json {
                        println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
                    } else if ci {
                        let summary_txt = ci_report::generate_github_summary(&res, duration_ms);
                        print!("{summary_txt}");
                    } else {
                        print_report(&res);
                    }
                    if res.overall_passed {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::from(1)
                    }
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    ExitCode::from(2)
                }
            }
        }

        Commands::Trace {
            project,
            input,
            overlays,
            export_repro,
            json,
        } => match verify_runtime_trace_file(&project, &overlays, &input) {
            Ok(report) => {
                if let Some(repro_path) = export_repro {
                    if let Ok(content) = serde_json::to_string_pretty(&report.repro_scenarios) {
                        if let Err(e) = std::fs::write(&repro_path, content) {
                            eprintln!("Failed to write repro file: {e}");
                            return ExitCode::from(2);
                        }
                    }
                }
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).unwrap_or_default()
                    );
                } else {
                    println!("=== Runtime Trace Verification ({}) ===", report.driver);
                    println!(
                        "  Flows: {} total | {} PASS | {} ENVIRONMENT_DRIFT | {} RUNTIME_BUG",
                        report.total_flows,
                        report.passed_flows,
                        report.environment_drifts,
                        report.runtime_bugs
                    );
                    for f in &report.findings {
                        println!(
                            "  [{}] [{}] flow={} t={}ms — {}",
                            f.blame, f.code, f.flow_id, f.timestamp_ms, f.message
                        );
                    }
                    if !report.repro_scenarios.is_empty() {
                        println!(
                            "  Minimal repro scenarios generated: {}",
                            report.repro_scenarios.len()
                        );
                    }
                    if report.passed {
                        println!("\nRESULT: VERIFIED ✓");
                    } else {
                        let blame = report
                            .primary_blame
                            .map(|b| b.to_string())
                            .unwrap_or_else(|| "RUNTIME_BUG".into());
                        println!("\nRESULT: FAILED — Primary blame: {blame}");
                    }
                }
                if report.passed {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                }
            }
            Err(e) => {
                eprintln!("Error: {e}");
                ExitCode::from(2)
            }
        },

        Commands::Workbench {
            project,
            overlays,
            components,
            port,
        } => {
            let runtime_dir = driver_runner::resolve_runtime_dir();
            let opts = RunOptions {
                overlays,
                components,
                ..Default::default()
            };
            if let Err(e) =
                workbench::serve_workbench_with_options(&project, &runtime_dir, port, &opts)
            {
                eprintln!("Workbench error: {e}");
                return ExitCode::from(2);
            }
            ExitCode::SUCCESS
        }

        Commands::Docs {
            project,
            overlays,
            format,
            out,
        } => match analyze_and_check_with_options(
            &project,
            &RunOptions {
                overlays,
                ..Default::default()
            },
        ) {
            Ok(mut res) => {
                // Hydrate live verification results from configured local SQLite history if present
                let db_file = yanluo_engine::history::project_history_db_path(&project, &res.config.storage);
                if db_file.exists() {
                    if let Ok(store) = HistoryStore::open_with_storage(&project, &res.config.storage) {
                        if let Ok(Some(latest)) = store.load_latest_reports() {
                            res.logic_report = latest.logic_report;
                            res.api_report = latest.api_report;
                            res.story_report = latest.story_report;
                            res.driver_report = latest.driver_report;
                            res.browser_report = latest.browser_report;
                            res.http_report = latest.http_report;
                            res.external_report = latest.external_report;
                            res.coverage = Some(coverage::compute_coverage(
                                &res.spec,
                                res.logic_report.as_ref(),
                                res.api_report.as_ref(),
                                res.story_report.as_ref(),
                                res.driver_report.as_ref(),
                                res.browser_report.as_ref(),
                            ));
                            let any_failed = [
                                res.logic_report.as_ref(),
                                res.api_report.as_ref(),
                                res.story_report.as_ref(),
                                res.driver_report.as_ref(),
                                res.browser_report.as_ref(),
                                res.http_report.as_ref(),
                                res.external_report.as_ref(),
                            ]
                            .into_iter()
                            .flatten()
                            .any(|r| !r.passed);
                            if any_failed {
                                res.overall_passed = false;
                            }
                        }
                    }
                }

                let rendered = match format.to_lowercase().as_str() {
                    "md" | "markdown" => docgen::generate_living_markdown(&res),
                    "html" | "htm" => docgen::generate_living_html(&res),
                    other => {
                        eprintln!("Unknown format `{other}`. Allowed: md | html");
                        return ExitCode::from(2);
                    }
                };

                if let Some(path) = out {
                    if let Some(parent) = path.parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                    }
                    if let Err(e) = std::fs::write(&path, rendered) {
                        eprintln!("Failed to write documentation: {e}");
                        return ExitCode::from(2);
                    }
                    println!("Living product documentation written to {}", path.display());
                } else {
                    print!("{rendered}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                ExitCode::from(2)
            }
        },
    }
}

fn print_discovery_report(res: &FullCheckResult) {
    let spec = &res.spec;
    println!("=== Yanluo Discovery: {} ===", spec.project_name);
    if let Some(rt) = &spec.runtime {
        let ver = rt.version.as_deref().map(|v| format!(" ({v})")).unwrap_or_default();
        println!("  Runtime:              {}{}", rt.name, ver);
    }
    println!("  Pages:                {}", spec.pages.len());
    println!("  API Routes:           {}", spec.api_routes.len());
    println!("  User Flows (@story):  {}", spec.stories.len());
    println!("  Logic Rules (@case):  {}", spec.logic_cases.len());
    println!("  UI Components:        {} (client: {})",
        spec.ui_components.len(),
        spec.ui_components.iter().filter(|c| c.is_client).count()
    );
    println!("  Contracts:            {} functions | {} HTTP | {} invariants",
        spec.functions.len(),
        spec.http_contracts.len(),
        spec.states.iter().map(|s| s.invariants.len()).sum::<usize>()
    );
    if !spec.skipped_files.is_empty() {
        println!("  Skipped files:        {}", spec.skipped_files.len());
    }

    let interactive: Vec<_> = spec
        .ui_components
        .iter()
        .filter(|c| {
            c.is_client
                && (!c.extracted_ui.inputs.is_empty()
                    || !c.extracted_ui.fetch_calls.is_empty()
                    || !c.extracted_ui.triggers.is_empty())
        })
        .collect();

    if !interactive.is_empty() {
        println!("\nInteractive Client Components ({}):", interactive.len());
        for c in interactive.iter().take(20) {
            let fetches: Vec<String> = c
                .extracted_ui
                .fetch_calls
                .iter()
                .map(|f| format!("{} {}", f.method, f.url))
                .collect();
            println!(
                "  - {} ({}) | inputs={} | triggers={} | fetch={:?} | members={}",
                c.name,
                c.module_path,
                c.extracted_ui.inputs.len(),
                c.extracted_ui.triggers.len(),
                fetches,
                c.extracted_ui.member_calls.len()
            );
        }
        if interactive.len() > 20 {
            println!("  ... and {} more", interactive.len() - 20);
        }
    }

    if !spec.api_routes.is_empty() {
        println!("\nDiscovered API Routes ({}):", spec.api_routes.len());
        for api in spec.api_routes.iter().take(15) {
            println!(
                "  - {} [{}] statuses={:?} errors={:?}",
                api.route,
                api.methods.join(","),
                api.observed_statuses,
                api.observed_error_codes
            );
        }
        if spec.api_routes.len() > 15 {
            println!("  ... and {} more", spec.api_routes.len() - 15);
        }
    }
}

fn print_report(res: &FullCheckResult) {
    println!("=== Yanluo: {} ===", res.spec.project_name);
    println!(
        "  Contracts: {} functions | {} UI components | {} invariants | {} logic rules | {} user stories | {} pages",
        res.model_report.checked_functions,
        res.model_report.checked_ui_components,
        res.model_report.checked_invariants,
        res.spec.logic_cases.len(),
        res.spec.stories.len(),
        res.spec.pages.len()
    );
    println!(
        "  Model Check (Spec):  {}",
        if res.model_report.spec_valid { "PASS" } else { "FAIL (SPEC_DEFECT)" }
    );
    println!(
        "  Static UI (OXC):     {}",
        if res.model_report.ui_static_valid {
            "PASS"
        } else {
            "FAIL (UI_STATIC_DEFECT)"
        }
    );
    println!("  Snapshot Hash:       {}", &res.snapshot.hash[..12]);

    if !res.model_report.diagnostics.is_empty() {
        println!("\nDiagnostics:");
        for d in &res.model_report.diagnostics {
            let sev = match d.severity {
                Severity::Error => "ERROR",
                Severity::Warning => "WARN ",
                Severity::Info => "INFO ",
            };
            let loc = d
                .location
                .as_ref()
                .map(|l| format!(" @ {l}"))
                .unwrap_or_default();
            println!("  [{sev}] [{}] {} — {}{loc}", d.blame, d.code, d.message);
            if let Some(h) = &d.hint {
                println!("          Hint: {h}");
            }
        }
    }

    for (label, report_opt) in [
        ("Business Logic Driver", &res.logic_report),
        ("API Route Driver", &res.api_report),
        ("Code-UI Driver", &res.driver_report),
        ("User Story Driver", &res.story_report),
        ("HTTP Driver", &res.http_report),
        ("Browser Driver", &res.browser_report),
        ("External Driver", &res.external_report),
    ] {
        if let Some(dr) = report_opt {
            println!(
                "\n{label} ({}): {}/{} checks passed",
                dr.driver, dr.passed_branches, dr.total_branches
            );
            for br in &dr.results {
                let icon = if br.passed { "PASS" } else { "FAIL" };
                println!(
                    "  [{icon}] {} -> route={} ({}ms)",
                    br.scenario_id, br.observed.route, br.duration_ms
                );
                for chk in &br.checks {
                    let ci = if chk.passed { "✓" } else { "✗" };
                    println!("         {ci} {}: {}", chk.label, chk.detail);
                }
            }
        }
    }

    println!();
    if res.overall_passed {
        println!("RESULT: VERIFIED ✓");
    } else {
        let blame = res
            .primary_blame
            .map(|b| b.to_string())
            .unwrap_or_else(|| "UNKNOWN".to_string());
        println!("RESULT: FAILED — Primary blame: {blame}");
    }
}
