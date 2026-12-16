use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use auon_engine::{
    analyze_and_check, analyze_and_check_with_options, ci_report, coverage, docgen, driver_runner,
    history::HistoryStore, snapshot_store, verify_project_with_options, verify_runtime_trace_file,
    workbench, DriverSelection, FullCheckResult, RunOptions,
};
use auon_ir::Severity;

#[derive(Parser)]
#[command(
    name = "auon",
    version,
    about = "Auon — JSDoc-Contracts, Model Checker & Deterministischer Next.js Code-UI-Driver"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Analysiert TS/TSX + JSDoc-Contracts und prüft Spec-Konsistenz & statische UI-Abdeckung
    Check {
        /// Pfad zum Zielprojekt
        project: PathBuf,
        /// Optionale externe Contract-Overlay-Datei(en) (nicht-invasiv)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Prüft zusätzlich gegen gespeicherten auon.snapshot.json
        #[arg(long)]
        snapshot: bool,
        /// Maschinenlesbare JSON-Ausgabe
        #[arg(long)]
        json: bool,
    },
    /// Durchsucht ein Next.js-Projekt (auch ohne Annotationen) nach Seiten, API-Routen, Client-Komponenten & Effekten
    Discover {
        /// Pfad zum Zielprojekt
        project: PathBuf,
        /// Maschinenlesbare JSON-Ausgabe
        #[arg(long)]
        json: bool,
    },
    /// Erzeugt oder vergleicht den semantischen Contract-Snapshot (auon.snapshot.json)
    Snapshot {
        /// Pfad zum Zielprojekt
        project: PathBuf,
        /// Optionale externe Contract-Overlay-Datei(en)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Schreibt bzw. aktualisiert auon.snapshot.json
        #[arg(long)]
        update: bool,
    },
    /// Vollständige End-to-End-Verifikation: Model-Check + Static UI + Code-UI / HTTP / Browser / External Driver
    Verify {
        /// Pfad zum Zielprojekt
        project: PathBuf,
        /// Driver-Auswahl: code-ui | http | browser | external | all
        #[arg(long, default_value = "code-ui")]
        driver: String,
        /// Basis-URL der laufenden Anwendung (für `--driver http`, `browser` oder `all`)
        #[arg(long)]
        base_url: Option<String>,
        /// Befehl für externen `ve-driver-v1` JSON-RPC-Driver (z. B. Unity-Bridge)
        #[arg(long)]
        external_driver: Option<String>,
        /// Optionale externe Contract-Overlay-Datei(en) (nicht-invasiv)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Optionaler Komponenten-Filter (z. B. --component NewsLetterForm)
        #[arg(long = "component")]
        components: Vec<String>,
        /// Gezielter Browser-Routen-Filter (z. B. --only-route /en/dashboard)
        #[arg(long = "only-route")]
        only_routes: Vec<String>,
        /// Gezielter Browser-Story-ID-Filter (z. B. --only-story story_us_001)
        #[arg(long = "only-story")]
        only_stories: Vec<String>,
        /// Prüft zusätzlich gegen auon.snapshot.json
        #[arg(long)]
        snapshot: bool,
        /// CI/CD-Modus: kompakter Output, strikter Exit-Code (0/1) und automatisches $GITHUB_STEP_SUMMARY
        #[arg(long)]
        ci: bool,
        /// Schreibt standardkonformes JUnit-XML (für GitHub Actions / GitLab CI / Jenkins)
        #[arg(long)]
        junit: Option<PathBuf>,
        /// Schreibt eine Markdown-CI-Zusammenfassung (GitHub Step Summary Format)
        #[arg(long)]
        summary: Option<PathBuf>,
        /// Schreibt den vollständigen JSON-Report in eine Datei
        #[arg(long = "json-report")]
        json_report: Option<PathBuf>,
        /// Maschinenlesbare JSON-Ausgabe auf stdout
        #[arg(long)]
        json: bool,
    },
    /// Verifiziert reale Laufzeit-Traces (JSONL mit flow_id) gegen Invarianten & @assumes (ENVIRONMENT_DRIFT vs. RUNTIME_BUG)
    Trace {
        /// Pfad zum Zielprojekt
        project: PathBuf,
        /// Pfad zur JSONL-Trace-Datei
        #[arg(long)]
        input: PathBuf,
        /// Optionale externe Contract-Overlay-Datei(en)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Exportiert minimale Repro-Szenarien für erkannte RUNTIME_BUGs als JSON
        #[arg(long)]
        export_repro: Option<PathBuf>,
        /// Maschinenlesbare JSON-Ausgabe
        #[arg(long)]
        json: bool,
    },
    /// Startet die interaktive Branch-Workbench (deterministische Webanwendung im Browser)
    Workbench {
        /// Pfad zum Zielprojekt
        project: PathBuf,
        /// Optionale externe Contract-Overlay-Datei(en) (nicht-invasiv)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Optionaler Komponenten-Filter (z. B. --component LoginForm)
        #[arg(long = "component")]
        components: Vec<String>,
        /// Lokaler HTTP-Port
        #[arg(long, default_value_t = 4173)]
        port: u16,
    },
    /// Generiert lebende, verifizierte Produkt-Dokumentation (Markdown oder HTML) inkl. letztem SQLite-Prüfstatus
    Docs {
        /// Pfad zum Zielprojekt
        project: PathBuf,
        /// Optionale externe Contract-Overlay-Datei(en)
        #[arg(long = "overlay")]
        overlays: Vec<PathBuf>,
        /// Ausgabeformat: md | html
        #[arg(long, default_value = "md")]
        format: String,
        /// Optionale Zieldatei (sonst Ausgabe auf stdout)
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
                eprintln!("Fehler: {e}");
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
                eprintln!("Fehler: {e}");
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
                                "Contract-Snapshot gespeichert: {} (Hash: {})",
                                path.display(),
                                &res.snapshot.hash[..12]
                            );
                            ExitCode::SUCCESS
                        }
                        Err(e) => {
                            eprintln!("Fehler beim Speichern: {e}");
                            ExitCode::from(2)
                        }
                    }
                } else if let Some(diff) = res.snapshot_diff {
                    if diff.identical {
                        println!(
                            "Contract-Snapshot ist aktuell (Hash: {}).",
                            &diff.current_hash[..12]
                        );
                        ExitCode::SUCCESS
                    } else {
                        println!(
                            "SNAPSHOT_DRIFT erkannt ({} -> {}):",
                            &diff.previous_hash[..12],
                            &diff.current_hash[..12]
                        );
                        for ch in &diff.changes {
                            println!("  - [{}] {} — {}", ch.kind, ch.target, ch.detail);
                        }
                        ExitCode::from(1)
                    }
                } else {
                    println!("Noch kein auon.snapshot.json vorhanden. Nutze `--update` zum Anlegen.");
                    ExitCode::from(1)
                }
            }
            Err(e) => {
                eprintln!("Fehler: {e}");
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
                        "Unbekannter Driver `{other}`. Erlaubt: code-ui | http | browser | external | all"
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
                            eprintln!("Konnte JUnit-XML nicht schreiben ({}): {e}", junit_path.display());
                            return ExitCode::from(2);
                        }
                        if ci {
                            eprintln!("[CI] JUnit-Report geschrieben: {}", junit_path.display());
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
                                    "Konnte Summary-Datei nicht schreiben ({}): {e}",
                                    summary_path.display()
                                );
                                return ExitCode::from(2);
                            }
                            if ci {
                                eprintln!(
                                    "[CI] Markdown-Summary geschrieben: {}",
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
                                "Konnte JSON-Report nicht schreiben ({}): {e}",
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
                    eprintln!("Fehler: {e}");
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
                            eprintln!("Konnte Repro-Datei nicht schreiben: {e}");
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
                    println!("=== Runtime-Trace-Verifikation ({}) ===", report.driver);
                    println!(
                        "  Flows: {} gesamt | {} PASS | {} ENVIRONMENT_DRIFT | {} RUNTIME_BUG",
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
                            "  Minimale Repro-Szenarien erzeugt: {}",
                            report.repro_scenarios.len()
                        );
                    }
                    if report.passed {
                        println!("\nERGEBNIS: VERIFIED ✓");
                    } else {
                        let blame = report
                            .primary_blame
                            .map(|b| b.to_string())
                            .unwrap_or_else(|| "RUNTIME_BUG".into());
                        println!("\nERGEBNIS: FAILED — Hauptursache: {blame}");
                    }
                }
                if report.passed {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                }
            }
            Err(e) => {
                eprintln!("Fehler: {e}");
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
                eprintln!("Workbench-Fehler: {e}");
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
                let db_file = auon_engine::history::project_history_db_path(&project, &res.config.storage);
                if db_file.exists() {
                    if let Ok(store) = HistoryStore::open_with_storage(&project, &res.config.storage) {
                        if let Ok(Some(latest)) = store.load_latest_reports() {
                            res.logic_report = latest.logic_report;
                            res.api_report = latest.api_report;
                            res.story_report = latest.story_report;
                            res.driver_report = latest.driver_report;
                            res.browser_report = latest.browser_report;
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
                                res.driver_report.as_ref(),
                                res.browser_report.as_ref(),
                                res.http_report.as_ref(),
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
                        eprintln!("Unbekanntes Format `{other}`. Erlaubt: md | html");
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
                        eprintln!("Konnte Doku nicht schreiben: {e}");
                        return ExitCode::from(2);
                    }
                    println!("Lebende Produkt-Dokumentation geschrieben nach {}", path.display());
                } else {
                    print!("{rendered}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Fehler: {e}");
                ExitCode::from(2)
            }
        },
    }
}

fn print_discovery_report(res: &FullCheckResult) {
    let spec = &res.spec;
    println!("=== Auon Discovery: {} ===", spec.project_name);
    println!("  Pages (App Router):   {}", spec.pages.len());
    println!("  API Routes:           {}", spec.api_routes.len());
    println!("  UI-Komponenten:       {} (davon Client: {})",
        spec.ui_components.len(),
        spec.ui_components.iter().filter(|c| c.is_client).count()
    );
    println!("  Stylesheets:          {}", spec.stylesheets.len());
    println!("  Contracts:            {} Funktionen | {} HTTP | {} Invarianten",
        spec.functions.len(),
        spec.http_contracts.len(),
        spec.states.iter().map(|s| s.invariants.len()).sum::<usize>()
    );
    if !spec.skipped_files.is_empty() {
        println!("  Übersprungene Dateien: {}", spec.skipped_files.len());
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
        println!("\nInteraktive Client-Komponenten ({}):", interactive.len());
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
            println!("  ... und {} weitere", interactive.len() - 20);
        }
    }

    if !spec.api_routes.is_empty() {
        println!("\nEntdeckte Next.js API-Routen ({}):", spec.api_routes.len());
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
            println!("  ... und {} weitere", spec.api_routes.len() - 15);
        }
    }
}

fn print_report(res: &FullCheckResult) {
    println!("=== Auon: {} ===", res.spec.project_name);
    println!(
        "  Contracts: {} Funktionen | {} UI-Komponenten | {} Invarianten | {} Logik-Regeln | {} User Stories | {} Seiten",
        res.model_report.checked_functions,
        res.model_report.checked_ui_components,
        res.model_report.checked_invariants,
        res.spec.logic_cases.len(),
        res.spec.stories.len(),
        res.spec.pages.len()
    );
    println!(
        "  Model-Check (Spec):  {}",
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
    println!("  Snapshot-Hash:       {}", &res.snapshot.hash[..12]);

    if !res.model_report.diagnostics.is_empty() {
        println!("\nDiagnosen:");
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
                println!("          Hinweis: {h}");
            }
        }
    }

    for (label, report_opt) in [
        ("Business-Logik-Driver", &res.logic_report),
        ("API-Route-Driver", &res.api_report),
        ("Code-UI-Driver", &res.driver_report),
        ("User-Story-Driver", &res.story_report),
        ("HTTP-Driver", &res.http_report),
        ("Browser-Driver", &res.browser_report),
        ("External-Driver", &res.external_report),
    ] {
        if let Some(dr) = report_opt {
            println!(
                "\n{label} ({}): {}/{} Checks bestanden",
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
        println!("ERGEBNIS: VERIFIED ✓");
    } else {
        let blame = res
            .primary_blame
            .map(|b| b.to_string())
            .unwrap_or_else(|| "UNKNOWN".to_string());
        println!("ERGEBNIS: FAILED — Hauptursache: {blame}");
    }
}
