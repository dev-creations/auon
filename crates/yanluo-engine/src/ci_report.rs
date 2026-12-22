use std::fmt::Write;

use yanluo_driver_proto::{BranchExecutionResult, DriverVerificationReport};

use crate::FullCheckResult;

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\n' && c != '\r' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn write_testsuite(
    out: &mut String,
    name: &str,
    items: &[&BranchExecutionResult],
) {
    if items.is_empty() {
        return;
    }
    let total = items.len();
    let failures = items.iter().filter(|r| !r.passed).count();
    let total_ms: u64 = items.iter().map(|r| r.duration_ms).sum();
    let _ = writeln!(
        out,
        r#"  <testsuite name="{}" tests="{}" failures="{}" errors="0" time="{:.3}">"#,
        xml_escape(name),
        total,
        failures,
        total_ms as f64 / 1000.0
    );
    for r in items {
        let _ = write!(
            out,
            r#"    <testcase classname="{}" name="{}" time="{:.3}""#,
            xml_escape(&r.observed.route),
            xml_escape(&format!("{} ({})", r.component, r.outcome)),
            r.duration_ms as f64 / 1000.0
        );
        if r.passed {
            out.push_str(" />\n");
        } else {
            out.push_str(">\n");
            let fail_msg = r
                .checks
                .iter()
                .filter(|c| !c.passed)
                .map(|c| format!("{}: {}", c.label, c.detail))
                .collect::<Vec<_>>()
                .join(" | ");
            let blame = r
                .blame
                .map(|b| format!("{b:?}"))
                .unwrap_or_else(|| "FAIL".to_string());
            let _ = writeln!(
                out,
                r#"      <failure type="{}" message="{}">{}</failure>"#,
                xml_escape(&blame),
                xml_escape(&fail_msg),
                xml_escape(&fail_msg)
            );
            out.push_str("    </testcase>\n");
        }
    }
    out.push_str("  </testsuite>\n");
}

/// Generates standards-compliant JUnit XML (compatible with GitHub Actions, GitLab CI, Jenkins, Azure DevOps).
pub fn generate_junit_xml(state: &FullCheckResult) -> String {
    let mut suites_buf = String::new();
    let mut grand_total = 0usize;
    let mut grand_failures = 0usize;
    let mut grand_ms = 0u64;

    // 1. Static model & drift checks
    let diag_errors: Vec<_> = state
        .model_report
        .diagnostics
        .iter()
        .filter(|d| d.severity == yanluo_ir::Severity::Error)
        .collect();
    grand_total += 1 + diag_errors.len();
    grand_failures += diag_errors.len();
    let _ = writeln!(
        suites_buf,
        r#"  <testsuite name="yanluo-static-model" tests="{}" failures="{}" errors="0" time="0.000">"#,
        1 + diag_errors.len(),
        diag_errors.len()
    );
    suites_buf.push_str(
        r#"    <testcase classname="yanluo.model" name="Spec &amp; Static UI Consistency" time="0.000" />"#,
    );
    suites_buf.push('\n');
    for d in &diag_errors {
        let _ = writeln!(
            suites_buf,
            r#"    <testcase classname="yanluo.model" name="{}" time="0.000"><failure type="{:?}" message="{}">{}</failure></testcase>"#,
            xml_escape(&d.code),
            d.blame,
            xml_escape(&d.message),
            xml_escape(&d.message)
        );
    }
    suites_buf.push_str("  </testsuite>\n");

    let mut add_report = |suite_name: &str, rep: Option<&DriverVerificationReport>| {
        if let Some(r) = rep {
            let refs: Vec<&BranchExecutionResult> = r.results.iter().collect();
            grand_total += refs.len();
            grand_failures += refs.iter().filter(|x| !x.passed).count();
            grand_ms += refs.iter().map(|x| x.duration_ms).sum::<u64>();
            write_testsuite(&mut suites_buf, suite_name, &refs);
        }
    };

    add_report("yanluo-logic", state.logic_report.as_ref());
    add_report("yanluo-api", state.api_report.as_ref());
    add_report("yanluo-ui-contracts", state.driver_report.as_ref());
    add_report("yanluo-http", state.http_report.as_ref());

    if let Some(br) = &state.browser_report {
        let pages: Vec<&BranchExecutionResult> = br
            .results
            .iter()
            .filter(|r| !r.scenario_id.starts_with("browser_story::"))
            .collect();
        let stories: Vec<&BranchExecutionResult> = br
            .results
            .iter()
            .filter(|r| r.scenario_id.starts_with("browser_story::"))
            .collect();
        grand_total += pages.len() + stories.len();
        grand_failures += pages.iter().filter(|x| !x.passed).count()
            + stories.iter().filter(|x| !x.passed).count();
        grand_ms += br.results.iter().map(|x| x.duration_ms).sum::<u64>();
        write_testsuite(&mut suites_buf, "yanluo-browser-pages", &pages);
        write_testsuite(&mut suites_buf, "yanluo-browser-stories", &stories);
    }

    let mut out = String::new();
    out.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    out.push('\n');
    let _ = writeln!(
        out,
        r#"<testsuites name="yanluo ({})" tests="{}" failures="{}" errors="0" time="{:.3}">"#,
        xml_escape(&state.spec.project_name),
        grand_total,
        grand_failures,
        grand_ms as f64 / 1000.0
    );
    out.push_str(&suites_buf);
    out.push_str("</testsuites>\n");
    out
}

/// Generates a compact Markdown CI summary directly suitable for `$GITHUB_STEP_SUMMARY`.
pub fn generate_github_summary(state: &FullCheckResult, duration_ms: u64) -> String {
    let mut reports: Vec<(&str, &DriverVerificationReport)> = Vec::new();
    if let Some(r) = &state.logic_report {
        reports.push(("Business Logic (`@case`)", r));
    }
    if let Some(r) = &state.api_report {
        reports.push(("HTTP / API Engine", r));
    }
    if let Some(r) = &state.driver_report {
        reports.push(("UI Contracts (`@ui.action`)", r));
    }
    if let Some(r) = &state.browser_report {
        reports.push(("Browser (Chromium Pages & Stories)", r));
    }
    if let Some(r) = &state.http_report {
        reports.push(("HTTP Contracts", r));
    }

    let total: usize = reports.iter().map(|(_, r)| r.total_branches).sum();
    let passed: usize = reports.iter().map(|(_, r)| r.passed_branches).sum();
    let failed: usize = reports.iter().map(|(_, r)| r.failed_branches).sum();
    let ok = state.overall_passed && failed == 0;

    let mut out = String::new();
    let icon = if ok { "✅" } else { "❌" };
    let status_txt = if ok { "VERIFIED" } else { "FAILED" };
    let _ = writeln!(
        out,
        "## {icon} Yanluo — `{}`: **{status_txt}** ({passed}/{total} checks · {:.1}s)\n",
        state.spec.project_name,
        duration_ms as f64 / 1000.0
    );

    if let Some(rt) = &state.spec.runtime {
        let ver = rt.version.as_deref().map(|v| format!(" v{v}")).unwrap_or_default();
        let _ = writeln!(out, "- **Runtime:** {}{ver}", rt.name);
    }
    if let Some(cov) = &state.coverage {
        let _ = writeln!(
            out,
            "- **Coverage:** **{}%** ({} high · {} medium · {} low gaps)",
            cov.overall_percent, cov.high_gap_count, cov.medium_gap_count, cov.low_gap_count
        );
    }
    out.push('\n');

    out.push_str("| Engine | Status | Passed | Failed |\n|---|---|---:|---:|\n");
    for (name, rep) in &reports {
        let st = if rep.passed { "✅ PASS" } else { "❌ FAIL" };
        let _ = writeln!(
            out,
            "| {name} | {st} | {}/{} | {} |",
            rep.passed_branches, rep.total_branches, rep.failed_branches
        );
    }
    out.push('\n');

    if let Some(cov) = &state.coverage {
        out.push_str("### Coverage Dimensions\n\n");
        out.push_str("| Dimension | Coverage | Details |\n|---|---:|---|\n");
        for d in &cov.dimensions {
            let _ = writeln!(out, "| {} | **{}%** | {} |", d.label, d.percent, d.detail);
        }
        out.push('\n');
    }

    // List all failures clearly for fast CI triage
    let mut failure_lines = Vec::new();
    for d in &state.model_report.diagnostics {
        if d.severity == yanluo_ir::Severity::Error {
            failure_lines.push(format!("- **[Model/{}]** {}", d.code, d.message));
        }
    }
    for (eng, rep) in &reports {
        for r in &rep.results {
            if !r.passed {
                let reason = r
                    .checks
                    .iter()
                    .filter(|c| !c.passed)
                    .map(|c| format!("**{}**: {}", c.label, c.detail))
                    .collect::<Vec<_>>()
                    .join(" · ");
                failure_lines.push(format!(
                    "- **[{eng}] `{}`** (`{}`) — {reason}",
                    r.component, r.observed.route
                ));
            }
        }
    }

    if !failure_lines.is_empty() {
        out.push_str("### ❌ Failed Checks\n\n");
        for line in failure_lines {
            out.push_str(&line);
            out.push('\n');
        }
        out.push('\n');
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use yanluo_driver_proto::{ObservedUiState, OracleCheck};

    #[test]
    fn generates_valid_junit_xml_and_github_summary() {
        let spec = yanluo_ir::ProjectSpec {
            project_name: "huatong".into(),
            root_dir: ".".into(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![],
            ui_components: vec![],
            pages: vec![],
            stylesheets: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            env_vars: vec![],
            stories: vec![],
            logic_cases: vec![],
            runtime: None,
            skipped_files: vec![],
        };
        let state = FullCheckResult {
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
            browser_report: Some(DriverVerificationReport {
                driver: "browser-chromium-driver".into(),
                passed: false,
                total_branches: 2,
                passed_branches: 1,
                failed_branches: 1,
                results: vec![
                    BranchExecutionResult {
                        scenario_id: "browser::/en::guest".into(),
                        flow_id: String::new(),
                        component: "/en".into(),
                        outcome: "Chromium (guest)".into(),
                        passed: true,
                        blame: None,
                        duration_ms: 850,
                        observed: ObservedUiState { route: "app/page.tsx".into(), ..Default::default() },
                        checks: vec![OracleCheck { label: "HTTP 200".into(), passed: true, detail: "OK".into() }],
                        trace: vec![],
                    },
                    BranchExecutionResult {
                        scenario_id: "browser_story::story_login".into(),
                        flow_id: String::new(),
                        component: "Login <Form> & Guard".into(),
                        outcome: "E2E Story (guest)".into(),
                        passed: false,
                        blame: Some(yanluo_ir::BlameLayer::BrowserDefect),
                        duration_ms: 1200,
                        observed: ObservedUiState { route: "app/login/page.tsx".into(), ..Default::default() },
                        checks: vec![OracleCheck { label: "expect visible".into(), passed: false, detail: "form <missing>".into() }],
                        trace: vec![],
                    },
                ],
            }),
            external_report: None,
            coverage: None,
            overall_passed: false,
            primary_blame: Some(yanluo_ir::BlameLayer::BrowserDefect),
        };

        let xml = generate_junit_xml(&state);
        assert!(xml.contains("<?xml version=\"1.0\""));
        assert!(xml.contains("name=\"yanluo-browser-pages\""));
        assert!(xml.contains("name=\"yanluo-browser-stories\""));
        assert!(xml.contains("Login &lt;Form&gt; &amp; Guard"));
        assert!(xml.contains("<failure type=\"BrowserDefect\""));

        let md = generate_github_summary(&state, 2050);
        assert!(md.contains("FAILED"));
        assert!(md.contains("1/2"));
        assert!(md.contains("Login <Form> & Guard"));
    }
}
