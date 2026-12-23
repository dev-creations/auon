use std::collections::BTreeMap;
use std::fmt::Write;

use yanluo_driver_proto::{BranchExecutionResult, DriverVerificationReport};
use yanluo_ir::{
    CleanupStep, ProjectSpec, StoryAssertion, StoryStep, TypeKind, UiExpectedEffect, UserStorySpec,
};
use yanluo_model_checker::ModelCheckReport;

use crate::FullCheckResult;

/// Generates human-readable Markdown documentation including Mermaid flowcharts directly from code contracts.
pub fn generate_markdown(spec: &ProjectSpec, report: &ModelCheckReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {} — Verified Specification\n\n", spec.project_name));
    out.push_str(&format!(
        "- **Spec Status:** {}\n",
        if report.spec_valid { "VERIFIED" } else { "SPEC_DEFECT" }
    ));
    out.push_str(&format!(
        "- **Static UI Status:** {}\n",
        if report.ui_static_valid { "VERIFIED" } else { "UI_STATIC_DEFECT" }
    ));
    out.push_str(&format!(
        "- **Discovered:** {} function contracts, {} UI components, {} invariants, {} routes\n\n",
        report.checked_functions,
        report.checked_ui_components,
        report.checked_invariants,
        spec.pages.len()
    ));

    if !spec.states.is_empty() {
        out.push_str("## System States & Invariants\n\n");
        for st in &spec.states {
            out.push_str(&format!("### `{}` (`{}`)\n\n", st.name, st.location.file));
            if let Some(doc) = &st.doc {
                out.push_str(&format!("{doc}\n\n"));
            }
            out.push_str("| Field | Type |\n|---|---|\n");
            for f in &st.fields {
                out.push_str(&format!("| `{}` | `{}` |\n", f.name, f.ty));
            }
            out.push('\n');
            if !st.invariants.is_empty() {
                out.push_str("**Invariants:**\n");
                for inv in &st.invariants {
                    out.push_str(&format!("- `{:?}`: `{}`\n", inv.kind, inv.expression));
                }
                out.push('\n');
            }
        }
    }

    if !spec.functions.is_empty() {
        out.push_str("## Function & Effect Contracts\n\n");
        for f in &spec.functions {
            out.push_str(&format!("### `{}` (`{}`)\n\n", f.name, f.module_path));
            if let Some(doc) = &f.doc {
                out.push_str(&format!("{doc}\n\n"));
            }
            if !f.params.is_empty() {
                out.push_str("**Parameters:**\n");
                for p in &f.params {
                    if let Some(c) = &p.constraint {
                        out.push_str(&format!("- `{}` (`{}`): `{}`\n", p.name, p.ts_type, c));
                    } else {
                        out.push_str(&format!("- `{}` (`{}`)\n", p.name, p.ts_type));
                    }
                }
                out.push('\n');
            }
            if !f.throws.is_empty() {
                out.push_str("**Synchronous Errors (`@throws`):**\n");
                for t in &f.throws {
                    out.push_str(&format!("- `{}`\n", t.condition));
                }
                out.push('\n');
            }
            if let Some(ret) = &f.returns {
                let async_label = if ret.is_async { "async" } else { "sync" };
                let budget = ret
                    .within_ms
                    .map(|ms| format!(" (within {ms}ms)"))
                    .unwrap_or_default();
                out.push_str(&format!("**Outcomes ({async_label}{budget}):**\n\n"));
                out.push_str("| Outcome | Fields |\n|---|---|\n");
                for o in &ret.outcomes {
                    let fields = if o.fields.is_empty() {
                        "—".to_string()
                    } else {
                        o.fields.iter().map(|x| format!("`{x}`")).collect::<Vec<_>>().join(", ")
                    };
                    out.push_str(&format!("| `{}` | {} |\n", o.name, fields));
                }
                out.push('\n');
            }
        }
    }

    if !spec.ui_components.is_empty() {
        out.push_str("## UI Components & Branch Flows\n\n");
        for comp in &spec.ui_components {
            if comp.actions.is_empty() {
                continue;
            }
            out.push_str(&format!("### `{}` (`{}`)\n\n", comp.name, comp.module_path));
            for act in &comp.actions {
                let target = act.target_function.as_deref().unwrap_or("local");
                out.push_str(&format!("#### Action `{}` → `{target}`\n\n", act.trigger));
                out.push_str("```mermaid\nflowchart LR\n");
                out.push_str(&format!("  T[\"{} ({})\"] --> F[\"{}\"]\n", comp.name, act.trigger, target));
                for (idx, br) in act.branches.iter().enumerate() {
                    let eff_str = br
                        .effects
                        .iter()
                        .map(format_effect)
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push_str(&format!(
                        "  F -->|\"{}\"| B{}[\"{}\"]\n",
                        br.outcome, idx, eff_str
                    ));
                }
                out.push_str("```\n\n");
            }
        }
    }

    if !spec.http_contracts.is_empty() {
        out.push_str("## HTTP / API Contracts\n\n");
        for hc in &spec.http_contracts {
            let budget = hc
                .within_ms
                .map(|ms| format!(" (within {ms}ms)"))
                .unwrap_or_default();
            out.push_str(&format!("### `{} {}`{budget}\n\n", hc.method, hc.path));
            if let Some(doc) = &hc.doc {
                out.push_str(&format!("{doc}\n\n"));
            }
            out.push_str("| Case | Status | Expected Fields / Body |\n|---|---|---|\n");
            for c in &hc.cases {
                let mut exp = Vec::new();
                for b in &c.expected_body_contains {
                    exp.push(format!("contains `\"{b}\"`"));
                }
                for f in &c.expected_json_fields {
                    exp.push(format!("field `{f}`"));
                }
                let exp_str = if exp.is_empty() {
                    "—".to_string()
                } else {
                    exp.join(", ")
                };
                out.push_str(&format!("| `{}` | `{}` | {} |\n", c.name, c.expected_status, exp_str));
            }
            out.push('\n');
        }
    }

    if !spec.types.is_empty() {
        out.push_str("## Extracted TypeScript Types\n\n");
        for (name, td) in &spec.types {
            if let TypeKind::DiscriminatedUnion { discriminant, variants } = &td.kind {
                out.push_str(&format!(
                    "- **`{name}`** (discriminated union on `{discriminant}`): {}\n",
                    variants
                        .iter()
                        .map(|v| format!("`{}`", v.name))
                        .collect::<Vec<_>>()
                        .join(" | ")
                ));
            }
        }
        out.push('\n');
    }

    out
}

fn format_effect(eff: &UiExpectedEffect) -> String {
    match eff {
        UiExpectedEffect::Route { path } => format!("route {path}"),
        UiExpectedEffect::ShowSlot { slot, contains_field } => match contains_field {
            Some(f) => format!("show {slot}({f})"),
            None => format!("show {slot}"),
        },
        UiExpectedEffect::HideSlot { slot } => format!("hide {slot}"),
        UiExpectedEffect::ShowText { text } => format!("show text(\"{text}\")"),
        UiExpectedEffect::NotCalled { function } => format!("!{function}"),
        UiExpectedEffect::Called { function } => format!("call {function}"),
        UiExpectedEffect::Raw { expression } => expression.clone(),
    }
}

fn format_story_step(step: &StoryStep) -> String {
    match step {
        StoryStep::Fill { target, value } => format!("Fill `{target}` = `\"{value}\"`"),
        StoryStep::Click { target } => format!("Click `{target}`"),
        StoryStep::Check { target, checked } => {
            if *checked {
                format!("Check checkbox `{target}`")
            } else {
                format!("Uncheck checkbox `{target}`")
            }
        }
        StoryStep::Select { target, value } => format!("Select `{target}` → `\"{value}\"`"),
        StoryStep::Submit => "Submit form (`submit`)".to_string(),
        StoryStep::Choose { effect, outcome } => format!("Effect `{effect}` → `{outcome}`"),
        StoryStep::SetLocale { locale } => format!("Set locale: `{locale}`"),
        StoryStep::Navigate { route } => format!("Navigate to `{route}`"),
        StoryStep::WaitMs { ms } => format!("Wait `{ms}ms`"),
        StoryStep::MockApi {
            method,
            path,
            status,
            body_json,
            network_error,
        } => {
            if let Some(err) = network_error {
                format!("Mock API `{method} {path}` → `{err}`")
            } else if let Some(body) = body_json {
                format!("Mock API `{method} {path}` → HTTP `{status}` (`{body}`)")
            } else {
                format!("Mock API `{method} {path}` → HTTP `{status}`")
            }
        }
        StoryStep::Expect { assertion } => match assertion {
            StoryAssertion::Text { text, negated } => {
                if *negated {
                    format!("Expect text NOT visible: `\"{text}\"`")
                } else {
                    format!("Expect text: `\"{text}\"`")
                }
            }
            StoryAssertion::Disabled { target, expected } => {
                format!(
                    "Expect `{target}` {}",
                    if *expected { "disabled" } else { "enabled" }
                )
            }
            StoryAssertion::Visible { target, expected } => {
                format!(
                    "Expect `{target}` {}",
                    if *expected { "visible" } else { "hidden" }
                )
            }
            StoryAssertion::Route { path } => format!("Expect route `{path}`"),
            StoryAssertion::NotFound => "Expect 404 / Not Found view".to_string(),
            StoryAssertion::Called { effect, negated } => {
                if *negated {
                    format!("Expect effect `{effect}` NOT called")
                } else {
                    format!("Expect effect `{effect}` called")
                }
            }
            StoryAssertion::CalledWith { effect, subset_json } => {
                format!("Expect `{effect}` with payload `{subset_json}`")
            }
            StoryAssertion::Error { expected } => {
                if *expected {
                    "Expect error state".to_string()
                } else {
                    "Expect no error".to_string()
                }
            }
            StoryAssertion::Api {
                method,
                path,
                status,
                save_var,
                save_path,
            } => {
                if let (Some(v), Some(p)) = (save_var, save_path) {
                    format!("Expect live API `{method} {path}` → HTTP `{status}` (save `{v} = response.{p}`)")
                } else {
                    format!("Expect live API `{method} {path}` → HTTP `{status}`")
                }
            }
        },
    }
}

fn format_cleanup_step(cl: &CleanupStep) -> String {
    match cl {
        CleanupStep::Api {
            method,
            path,
            body_json,
            expected_status,
        } => {
            let st = expected_status
                .map(|s| format!(" → HTTP `{s}`"))
                .unwrap_or_default();
            let body = body_json
                .as_deref()
                .map(|b| format!(" `{b}`"))
                .unwrap_or_default();
            format!("API `{method} {path}`{body}{st}")
        }
        CleanupStep::Ui { step } => format_story_step(step),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LiveStatus {
    Verified,
    Warn,
    Failed,
    Unchecked,
}

impl LiveStatus {
    fn md_badge(self) -> &'static str {
        match self {
            LiveStatus::Verified => "✅ VERIFIED",
            LiveStatus::Warn => "⚠️ WARN",
            LiveStatus::Failed => "❌ FAILED",
            LiveStatus::Unchecked => "○ Unchecked",
        }
    }

    fn html_class(self) -> &'static str {
        match self {
            LiveStatus::Verified => "badge-pass",
            LiveStatus::Warn => "badge-warn",
            LiveStatus::Failed => "badge-fail",
            LiveStatus::Unchecked => "badge-neutral",
        }
    }

    fn label(self) -> &'static str {
        match self {
            LiveStatus::Verified => "VERIFIED",
            LiveStatus::Warn => "WARN",
            LiveStatus::Failed => "FAILED",
            LiveStatus::Unchecked => "UNCHECKED",
        }
    }
}

fn strip_browser_suffix(id: &str) -> &str {
    for suffix in ["::chromium", "::firefox", "::webkit"] {
        if let Some(stripped) = id.strip_suffix(suffix) {
            return stripped;
        }
    }
    id
}

fn story_result<'a>(
    state: &'a FullCheckResult,
    story: &UserStorySpec,
) -> Option<&'a BranchExecutionResult> {
    if let Some(br) = &state.browser_report {
        let mut first_match: Option<&BranchExecutionResult> = None;
        for r in &br.results {
            let matches = r
                .scenario_id
                .strip_prefix("browser_story::")
                .map(|raw| strip_browser_suffix(raw) == story.id)
                .unwrap_or(false);
            if matches {
                if !r.passed {
                    return Some(r);
                }
                if first_match.is_none() {
                    first_match = Some(r);
                }
            }
        }
        if first_match.is_some() {
            return first_match;
        }
    }
    if let Some(sr) = &state.story_report {
        if let Some(found) = sr
            .results
            .iter()
            .find(|r| r.scenario_id == story.id || r.component == story.title)
        {
            return Some(found);
        }
    }
    None
}

fn result_has_warning(r: &BranchExecutionResult) -> bool {
    if r.outcome.contains('⚠') {
        return true;
    }
    r.trace.iter().any(|t| {
        t.data
            .as_ref()
            .and_then(|d| d.get("warning"))
            .and_then(|v| v.as_bool())
            == Some(true)
    })
}

fn result_screenshot_file(r: &BranchExecutionResult) -> Option<String> {
    r.trace.iter().find_map(|t| {
        t.data
            .as_ref()
            .and_then(|d| d.get("screenshot_file"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    })
}

fn status_of_result(res: Option<&BranchExecutionResult>) -> LiveStatus {
    match res {
        None => LiveStatus::Unchecked,
        Some(r) if !r.passed => LiveStatus::Failed,
        Some(r) if result_has_warning(r) => LiveStatus::Warn,
        Some(_) => LiveStatus::Verified,
    }
}

fn aggregate_totals(state: &FullCheckResult) -> (usize, usize, usize, bool) {
    let reps: [Option<&DriverVerificationReport>; 5] = [
        state.logic_report.as_ref(),
        state.api_report.as_ref(),
        state.driver_report.as_ref(),
        state.browser_report.as_ref(),
        state.http_report.as_ref(),
    ];
    let mut total = 0usize;
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut any_ran = false;
    for r in reps.into_iter().flatten() {
        any_ran = true;
        total += r.total_branches;
        passed += r.passed_branches;
        failed += r.failed_branches;
    }
    (passed, total, failed, any_ran)
}

fn group_stories_by_feature(stories: &[UserStorySpec]) -> BTreeMap<String, Vec<&UserStorySpec>> {
    let mut grouped: BTreeMap<String, Vec<&UserStorySpec>> = BTreeMap::new();
    for s in stories {
        let feat = if s.feature.trim().is_empty() {
            "General".to_string()
        } else {
            s.feature.clone()
        };
        grouped.entry(feat).or_default().push(s);
    }
    grouped
}

fn api_route_live_status(state: &FullCheckResult, route: &str) -> (LiveStatus, usize, usize) {
    let Some(rep) = &state.api_report else {
        return (LiveStatus::Unchecked, 0, 0);
    };
    let matching: Vec<&BranchExecutionResult> = rep
        .results
        .iter()
        .filter(|r| {
            r.observed.route == route
                || r.component.contains(route)
                || r.scenario_id.contains(route)
        })
        .collect();
    if matching.is_empty() {
        return (LiveStatus::Unchecked, 0, 0);
    }
    let passed = matching.iter().filter(|r| r.passed).count();
    let total = matching.len();
    let status = if passed == total {
        LiveStatus::Verified
    } else {
        LiveStatus::Failed
    };
    (status, passed, total)
}

fn summarize_api_params(api: &yanluo_ir::ApiRouteSpec) -> String {
    let mut parts = Vec::new();
    for ms in &api.method_schemas {
        for p in &ms.path_params {
            parts.push(format!("path:`{}` ({})", p.name, p.ty));
        }
        for p in &ms.query_params {
            parts.push(format!("query:`{}` ({})", p.name, p.ty));
        }
        for p in &ms.body_fields {
            parts.push(format!("body:`{}` ({})", p.name, p.ty));
        }
    }
    parts.sort();
    parts.dedup();
    if parts.is_empty() {
        "—".to_string()
    } else {
        parts.join(", ")
    }
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn slugify(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// Generates complete living product documentation in Markdown
/// including live verification status, co-located user stories, API reference,
/// business logic rules, UI contracts, and coverage.
pub fn generate_living_markdown(state: &FullCheckResult) -> String {
    let spec = &state.spec;
    let (passed, total, failed, any_ran) = aggregate_totals(state);
    let overall_badge = if !any_ran {
        "○ Not yet verified"
    } else if state.overall_passed && failed == 0 {
        "✅ VERIFIED"
    } else {
        "❌ FAILED"
    };

    let mut out = String::new();
    let _ = writeln!(
        out,
        "# {} — Living Product Documentation\n",
        spec.project_name
    );
    let _ = writeln!(
        out,
        "> **Verification Stamp:** {overall_badge} · **{passed}/{total} checks passed**",
    );
    if let Some(rt) = &spec.runtime {
        let ver = rt
            .version
            .as_deref()
            .map(|v| format!(" v{v}"))
            .unwrap_or_default();
        let _ = writeln!(out, "> **Runtime:** {}{ver}", rt.name);
    }
    if let Some(cov) = &state.coverage {
        let _ = writeln!(
            out,
            "> **Coverage:** **{}%** ({} high · {} medium · {} low gaps)",
            cov.overall_percent, cov.high_gap_count, cov.medium_gap_count, cov.low_gap_count
        );
    }
    let _ = writeln!(
        out,
        "> **Inventory:** {} user stories · {} pages · {} API routes · {} logic rules (`@case`) · {} UI components\n",
        spec.stories.len(),
        spec.pages.len(),
        spec.api_routes.len(),
        spec.logic_cases.len(),
        spec.ui_components.len()
    );

    // Coverage Dimensions
    if let Some(cov) = &state.coverage {
        out.push_str("## Coverage by Dimension\n\n");
        out.push_str("| Dimension | Coverage | Details |\n|---|---:|---|\n");
        for d in &cov.dimensions {
            let _ = writeln!(out, "| {} | **{}%** | {} |", d.label, d.percent, d.detail);
        }
        out.push('\n');
    }

    // 1. Co-located User Stories
    out.push_str(&format!(
        "## Verified User Stories ({})\n\n",
        spec.stories.len()
    ));
    if spec.stories.is_empty() {
        out.push_str("_No `@story` blocks defined in the project yet._\n\n");
    } else {
        let grouped = group_stories_by_feature(&spec.stories);
        for (feature, stories) in grouped {
            let _ = writeln!(out, "### {feature} ({})\n", stories.len());
            for story in stories {
                let res = story_result(state, story);
                let st = status_of_result(res);
                let dur = res
                    .map(|r| format!(" · {}ms", r.duration_ms))
                    .unwrap_or_default();
                let role = story.role.as_deref().unwrap_or("guest");
                let src = story
                    .target_file
                    .as_deref()
                    .unwrap_or(&story.location.file);

                let _ = writeln!(
                    out,
                    "#### {} — {}`{dur}`\n",
                    story.title,
                    st.md_badge()
                );
                let _ = writeln!(
                    out,
                    "- **Route:** `{}` · **Role:** `@as {}` · **Source:** `{}`",
                    story.target, role, src
                );
                if let Some(desc) = &story.description {
                    let _ = writeln!(out, "- **Description:** {desc}");
                }
                if let Some(r) = res {
                    if let Some(shot) = result_screenshot_file(r) {
                        let _ = writeln!(out, "- **Chromium Screenshot:** `{shot}`");
                    }
                }
                out.push_str("\n**Executable Steps:**\n\n");
                for (idx, step) in story.steps.iter().enumerate() {
                    let _ = writeln!(out, "{}. {}", idx + 1, format_story_step(step));
                }
                if !story.cleanup.is_empty() {
                    out.push_str("\n**Automatic Cleanup (`finally`):**\n\n");
                    for (idx, cl) in story.cleanup.iter().enumerate() {
                        let _ = writeln!(out, "{}. {}", idx + 1, format_cleanup_step(cl));
                    }
                }
                if let Some(r) = res {
                    let failed_checks: Vec<_> = r.checks.iter().filter(|c| !c.passed).collect();
                    if !failed_checks.is_empty() {
                        out.push_str("\n**Failed Checks:**\n");
                        for c in failed_checks {
                            let _ = writeln!(out, "- ❌ **{}:** {}", c.label, c.detail);
                        }
                    }
                }
                out.push('\n');
            }
        }
    }

    // 2. API Reference
    out.push_str(&format!("## API Reference ({})\n\n", spec.api_routes.len()));
    if !spec.api_routes.is_empty() {
        out.push_str("| Methods | Route | Auth | Extracted Parameters | Status Codes | Verification |\n|---|---|---|---|---|---|\n");
        for api in &spec.api_routes {
            let methods = api.methods.join(", ");
            let auth = if api.requires_auth { "🔒 Auth" } else { "Public" };
            let params = summarize_api_params(api);
            let statuses = if api.observed_statuses.is_empty() {
                "—".to_string()
            } else {
                api.observed_statuses
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let (st, p, t) = api_route_live_status(state, &api.route);
            let ver = if t > 0 {
                format!("{} ({p}/{t})", st.md_badge())
            } else {
                st.md_badge().to_string()
            };
            let _ = writeln!(
                out,
                "| `{methods}` | `{}` | {auth} | {params} | `{statuses}` | {ver} |",
                api.route
            );
        }
        out.push('\n');
    }

    // 3. Business Logic (@case)
    if !spec.logic_cases.is_empty() {
        out.push_str(&format!(
            "## Business Logic Rules (`@case` · {})\n\n",
            spec.logic_cases.len()
        ));
        let mut by_mod: BTreeMap<&str, Vec<&yanluo_ir::LogicCaseSpec>> = BTreeMap::new();
        for c in &spec.logic_cases {
            by_mod.entry(c.module_path.as_str()).or_default().push(c);
        }
        for (module, cases) in by_mod {
            let _ = writeln!(out, "### `{module}`\n");
            out.push_str("| Function | Rule (`@case`) | Input | Expected | Status |\n|---|---|---|---|---|\n");
            for c in cases {
                let exp = if let Some(ref th) = c.expected_throws {
                    format!("throws `{th}`")
                } else if let Some(ref val) = c.expected_json {
                    format!("`{val}`")
                } else {
                    "—".to_string()
                };
                let matched = state.logic_report.as_ref().and_then(|rep| {
                    rep.results.iter().find(|r| {
                        r.component == c.function_name && r.outcome == c.case_name
                    })
                });
                let st = status_of_result(matched).md_badge();
                let _ = writeln!(
                    out,
                    "| `{}` | `{}` | `{}` | {} | {st} |",
                    c.function_name,
                    c.case_name,
                    c.args_json.replace('|', "\\|"),
                    exp.replace('|', "\\|")
                );
            }
            out.push('\n');
        }
    }

    // 4. UI Contracts (@ui.action)
    let ui_with_actions: Vec<_> = spec
        .ui_components
        .iter()
        .filter(|c| !c.actions.is_empty())
        .collect();
    if !ui_with_actions.is_empty() {
        out.push_str(&format!(
            "## UI Contracts (`@ui.action` · {} components)\n\n",
            ui_with_actions.len()
        ));
        for comp in ui_with_actions {
            let _ = writeln!(out, "### `{}` (`{}`)\n", comp.name, comp.module_path);
            for act in &comp.actions {
                let target = act.target_function.as_deref().unwrap_or("local");
                let _ = writeln!(out, "#### Action `{}` → `{target}`\n", act.trigger);
                out.push_str("```mermaid\nflowchart LR\n");
                let _ = writeln!(
                    out,
                    "  T[\"{} ({})\"] --> F[\"{}\"]",
                    comp.name, act.trigger, target
                );
                for (idx, br) in act.branches.iter().enumerate() {
                    let eff_str = br
                        .effects
                        .iter()
                        .map(format_effect)
                        .collect::<Vec<_>>()
                        .join(", ");
                    let _ = writeln!(out, "  F -->|\"{}\"| B{}[\"{}\"]", br.outcome, idx, eff_str);
                }
                out.push_str("```\n\n");
            }
        }
    }

    // 5. CI/CD Integration Hint
    out.push_str("## CI/CD Verification\n\n");
    out.push_str("```bash\n");
    out.push_str("yanluo verify . --driver all --ci --junit yanluo-junit.xml --summary yanluo-summary.md\n");
    out.push_str("yanluo docs . --format html --out docs/product-spec.html\n");
    out.push_str("```\n");

    out
}

/// Generates standalone, print- and browser-ready HTML5 product documentation
/// with live verification status, sidebar table of contents, story cards, API reference & business logic.
pub fn generate_living_html(state: &FullCheckResult) -> String {
    let spec = &state.spec;
    let (passed, total, failed, any_ran) = aggregate_totals(state);
    let overall_class = if !any_ran {
        "badge-neutral"
    } else if state.overall_passed && failed == 0 {
        "badge-pass"
    } else {
        "badge-fail"
    };
    let overall_label = if !any_ran {
        "UNCHECKED"
    } else if state.overall_passed && failed == 0 {
        "VERIFIED ✓"
    } else {
        "FAILED ✗"
    };
    let cov_pct = state
        .coverage
        .as_ref()
        .map(|c| format!("{}%", c.overall_percent))
        .unwrap_or_else(|| "—".to_string());
    let runtime_label = spec
        .runtime
        .as_ref()
        .map(|r| {
            let v = r.version.as_deref().map(|x| format!(" v{x}")).unwrap_or_default();
            format!("{}{v}", r.name)
        })
        .unwrap_or_else(|| "Generic TypeScript".to_string());

    let grouped = group_stories_by_feature(&spec.stories);

    let mut toc = String::new();
    let _ = writeln!(toc, r##"<a href="#overview">Overview &amp; Coverage</a>"##);
    let _ = writeln!(
        toc,
        r##"<a href="#stories">User Stories ({})</a>"##,
        spec.stories.len()
    );
    for (feat, list) in &grouped {
        let _ = writeln!(
            toc,
            r##"<a class="toc-sub" href="#feat-{}">{} ({})</a>"##,
            slugify(feat),
            html_escape(feat),
            list.len()
        );
    }
    let _ = writeln!(
        toc,
        r##"<a href="#apis">API Reference ({})</a>"##,
        spec.api_routes.len()
    );
    let _ = writeln!(
        toc,
        r##"<a href="#logic">Business Logic ({})</a>"##,
        spec.logic_cases.len()
    );
    let _ = writeln!(toc, r##"<a href="#cicd">CI/CD Integration</a>"##);

    let mut stories_html = String::new();
    for (feat, list) in &grouped {
        let _ = writeln!(
            stories_html,
            r#"<div class="feature-group" id="feat-{}"><h3>{} <span class="count">{}</span></h3><div class="story-grid">"#,
            slugify(feat),
            html_escape(feat),
            list.len()
        );
        for s in list {
            let res = story_result(state, s);
            let st = status_of_result(res);
            let dur = res
                .map(|r| format!(" · {}ms", r.duration_ms))
                .unwrap_or_default();
            let role = s.role.as_deref().unwrap_or("guest");
            let src = s.target_file.as_deref().unwrap_or(&s.location.file);

            let mut steps_li = String::new();
            for step in &s.steps {
                let _ = writeln!(steps_li, "<li>{}</li>", html_escape(&format_story_step(step)));
            }
            let cleanup_html = if s.cleanup.is_empty() {
                String::new()
            } else {
                let mut cl_li = String::new();
                for cl in &s.cleanup {
                    let _ = writeln!(cl_li, "<li>{}</li>", html_escape(&format_cleanup_step(cl)));
                }
                format!(
                    r#"<div class="cleanup-box"><div class="cleanup-title">Automatic Cleanup (finally)</div><ol class="steps">{cl_li}</ol></div>"#
                )
            };
            let desc_html = s
                .description
                .as_deref()
                .map(|d| format!(r#"<p class="story-desc">{}</p>"#, html_escape(d)))
                .unwrap_or_default();

            let _ = writeln!(
                stories_html,
                r#"<article class="card story-card">
  <div class="card-head">
    <h4>{}</h4>
    <span class="badge {}">{}{}</span>
  </div>
  <div class="meta-row">
    <code>{}</code>
    <span class="pill">@as {}</span>
    <span class="muted">{}</span>
  </div>
  {}
  <ol class="steps">{}</ol>
  {}
</article>"#,
                html_escape(&s.title),
                st.html_class(),
                st.label(),
                html_escape(&dur),
                html_escape(&s.target),
                html_escape(role),
                html_escape(src),
                desc_html,
                steps_li,
                cleanup_html
            );
        }
        stories_html.push_str("</div></div>\n");
    }

    let mut apis_rows = String::new();
    for api in &spec.api_routes {
        let (st, p, t) = api_route_live_status(state, &api.route);
        let status_txt = if t > 0 {
            format!("{} ({p}/{t})", st.label())
        } else {
            st.label().to_string()
        };
        let methods = api.methods.join(", ");
        let auth = if api.requires_auth { "🔒 Auth" } else { "Public" };
        let params = summarize_api_params(api);
        let codes = if api.observed_statuses.is_empty() {
            "—".to_string()
        } else {
            api.observed_statuses
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let _ = writeln!(
            apis_rows,
            r#"<tr><td><code>{}</code></td><td><code>{}</code></td><td>{}</td><td>{}</td><td><code>{}</code></td><td><span class="badge {}">{}</span></td></tr>"#,
            html_escape(&methods),
            html_escape(&api.route),
            auth,
            html_escape(&params),
            html_escape(&codes),
            st.html_class(),
            html_escape(&status_txt)
        );
    }

    let mut logic_rows = String::new();
    for c in &spec.logic_cases {
        let matched = state.logic_report.as_ref().and_then(|rep| {
            rep.results
                .iter()
                .find(|r| r.component == c.function_name && r.outcome == c.case_name)
        });
        let st = status_of_result(matched);
        let exp = if let Some(ref th) = c.expected_throws {
            format!("throws {th}")
        } else {
            c.expected_json.clone().unwrap_or_else(|| "—".to_string())
        };
        let _ = writeln!(
            logic_rows,
            r#"<tr><td><code>{}</code></td><td><code>{}</code></td><td><code>{}</code></td><td><code>{}</code></td><td><span class="badge {}">{}</span></td></tr>"#,
            html_escape(&c.function_name),
            html_escape(&c.case_name),
            html_escape(&c.args_json),
            html_escape(&exp),
            st.html_class(),
            st.label()
        );
    }

    let mut cov_rows = String::new();
    if let Some(cov) = &state.coverage {
        for d in &cov.dimensions {
            let _ = writeln!(
                cov_rows,
                r#"<tr><td>{}</td><td><strong>{}%</strong></td><td>{}</td></tr>"#,
                html_escape(&d.label),
                d.percent,
                html_escape(&d.detail)
            );
        }
    }

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<link rel="icon" type="image/svg+xml" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 128 128' fill='none'%3E%3Crect width='128' height='128' rx='26' fill='%23F8F8F6'/%3E%3Cg transform='translate(8 8) scale(0.875)'%3E%3Cpath fill='%2312151C' fill-rule='evenodd' d='M41 9H87L119 41V87L87 119H41L9 87V41ZM46 20L20 46V82L46 108H82L108 82V46L82 20Z'/%3E%3Cpath fill='%2312151C' d='M25 64L48 41H60L40 64L60 87H48Z'/%3E%3Cpath fill='%2312151C' d='M103 64L80 41H68L88 64L68 87H80Z'/%3E%3Crect x='60' y='24' width='8' height='12' fill='%2312151C'/%3E%3Crect x='60' y='92' width='8' height='12' fill='%2312151C'/%3E%3Cpath fill='%23C81E1E' fill-rule='evenodd' d='M64 44L82 64L64 84L46 64ZM61 54V74H67V54Z'/%3E%3C/g%3E%3C/svg%3E" />
<title>{title} — Living Product Documentation</title>
<style>
  :root {{
    --bg: #0b0f14; --panel: #111821; --card: #151e29; --border: #223041;
    --text: #e6edf3; --muted: #8b9bb0; --accent: #38bdf8;
    --pass: #22c55e; --warn: #fbbf24; --fail: #f87171;
  }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: var(--bg); color: var(--text); line-height: 1.5; }}
  .layout {{ display: grid; grid-template-columns: 260px 1fr; min-height: 100vh; }}
  .toc {{ position: sticky; top: 0; height: 100vh; overflow-y: auto; padding: 24px 18px; background: var(--panel); border-right: 1px solid var(--border); }}
  .toc h2 {{ font-size: 13px; text-transform: uppercase; letter-spacing: .06em; color: var(--muted); margin: 0 0 12px; }}
  .toc a {{ display: block; padding: 6px 8px; border-radius: 6px; color: var(--text); text-decoration: none; font-size: 13px; }}
  .toc a:hover {{ background: rgba(56,189,248,.12); color: var(--accent); }}
  .toc a.toc-sub {{ padding-left: 18px; color: var(--muted); font-size: 12px; }}
  main {{ padding: 32px 42px; max-width: 1200px; }}
  .hero {{ background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 24px; margin-bottom: 28px; }}
  .hero-top {{ display: flex; justify-content: space-between; align-items: center; gap: 16px; flex-wrap: wrap; }}
  .hero h1 {{ margin: 0; font-size: 24px; }}
  .kpis {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 12px; margin-top: 18px; }}
  .kpi {{ background: var(--card); border: 1px solid var(--border); border-radius: 8px; padding: 12px 14px; }}
  .kpi-val {{ font-size: 20px; font-weight: 700; }}
  .kpi-lbl {{ font-size: 12px; color: var(--muted); }}
  section {{ margin-bottom: 36px; }}
  h2 {{ font-size: 19px; border-bottom: 1px solid var(--border); padding-bottom: 8px; margin-bottom: 16px; }}
  h3 {{ font-size: 15px; margin: 20px 0 10px; color: var(--accent); }}
  .count {{ font-size: 12px; color: var(--muted); font-weight: 500; }}
  .story-grid {{ display: grid; grid-template-columns: repeat(auto-fill, minmax(420px, 1fr)); gap: 14px; }}
  .card {{ background: var(--card); border: 1px solid var(--border); border-radius: 10px; padding: 16px; }}
  .card-head {{ display: flex; justify-content: space-between; align-items: flex-start; gap: 10px; }}
  .card-head h4 {{ margin: 0; font-size: 14px; }}
  .meta-row {{ display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin: 8px 0; font-size: 12px; }}
  .story-desc {{ margin: 6px 0 10px; font-size: 13px; color: var(--muted); }}
  .steps {{ margin: 8px 0 0; padding-left: 20px; font-size: 12.5px; color: #cbd5e1; }}
  .steps li {{ margin: 3px 0; }}
  .cleanup-box {{ margin-top: 10px; padding: 8px 10px; border-radius: 6px; background: rgba(56,189,248,.06); border: 1px dashed rgba(56,189,248,.32); }}
  .cleanup-title {{ font-size: 11px; font-weight: 600; color: var(--accent); text-transform: uppercase; letter-spacing: .04em; }}
  .badge {{ display: inline-block; padding: 2px 8px; border-radius: 999px; font-size: 11px; font-weight: 600; white-space: nowrap; }}
  .badge-pass {{ background: rgba(34,197,94,.16); color: var(--pass); border: 1px solid rgba(34,197,94,.35); }}
  .badge-warn {{ background: rgba(251,191,36,.16); color: var(--warn); border: 1px solid rgba(251,191,36,.35); }}
  .badge-fail {{ background: rgba(248,113,113,.16); color: var(--fail); border: 1px solid rgba(248,113,113,.35); }}
  .badge-neutral {{ background: rgba(148,163,184,.14); color: var(--muted); border: 1px solid rgba(148,163,184,.28); }}
  .pill {{ background: rgba(56,189,248,.14); color: var(--accent); padding: 1px 7px; border-radius: 4px; font-size: 11px; font-family: monospace; }}
  .muted {{ color: var(--muted); font-size: 11.5px; word-break: break-all; }}
  code {{ font-family: "JetBrains Mono", ui-monospace, SFMono-Regular, monospace; font-size: 12px; background: rgba(255,255,255,.06); padding: 1px 5px; border-radius: 4px; }}
  table {{ width: 100%; border-collapse: collapse; font-size: 12.5px; background: var(--card); border: 1px solid var(--border); border-radius: 8px; overflow: hidden; }}
  th, td {{ text-align: left; padding: 9px 12px; border-bottom: 1px solid var(--border); vertical-align: top; }}
  th {{ background: var(--panel); color: var(--muted); font-weight: 600; font-size: 11.5px; text-transform: uppercase; letter-spacing: .04em; }}
  pre {{ background: var(--panel); border: 1px solid var(--border); border-radius: 8px; padding: 14px; overflow-x: auto; font-size: 12.5px; }}
  @media (max-width: 900px) {{ .layout {{ grid-template-columns: 1fr; }} .toc {{ position: static; height: auto; }} .story-grid {{ grid-template-columns: 1fr; }} }}
</style>
</head>
<body>
<div class="layout">
  <aside class="toc">
    <h2>{title}</h2>
    {toc}
  </aside>
  <main>
    <div class="hero" id="overview">
      <div class="hero-top">
        <div>
          <h1>{title} — Living Product Documentation</h1>
          <div class="muted">Runtime: {runtime} · Automatically generated &amp; verified by Yanluo</div>
        </div>
        <span class="badge {overall_class}">{overall_label} · {passed}/{total}</span>
      </div>
      <div class="kpis">
        <div class="kpi"><div class="kpi-val">{stories_cnt}</div><div class="kpi-lbl">User Stories (@story)</div></div>
        <div class="kpi"><div class="kpi-val">{pages_cnt}</div><div class="kpi-lbl">Pages</div></div>
        <div class="kpi"><div class="kpi-val">{apis_cnt}</div><div class="kpi-lbl">API Routes</div></div>
        <div class="kpi"><div class="kpi-val">{logic_cnt}</div><div class="kpi-lbl">Logic Rules (@case)</div></div>
        <div class="kpi"><div class="kpi-val">{cov_pct}</div><div class="kpi-lbl">Overall Coverage</div></div>
      </div>
    </div>

    {cov_section}

    <section id="stories">
      <h2>Verified User Stories ({stories_cnt})</h2>
      {stories_html}
    </section>

    <section id="apis">
      <h2>API Reference ({apis_cnt})</h2>
      <table>
        <thead><tr><th>Methods</th><th>Route</th><th>Auth</th><th>Parameters</th><th>Status Codes</th><th>Status</th></tr></thead>
        <tbody>{apis_rows}</tbody>
      </table>
    </section>

    <section id="logic">
      <h2>Business Logic Rules ({logic_cnt})</h2>
      <table>
        <thead><tr><th>Function</th><th>Case</th><th>Input</th><th>Expected</th><th>Status</th></tr></thead>
        <tbody>{logic_rows}</tbody>
      </table>
    </section>

    <section id="cicd">
      <h2>CI/CD Integration</h2>
      <pre><code>yanluo verify . --driver all --ci --junit yanluo-junit.xml --summary yanluo-summary.md
yanluo docs . --format html --out docs/product-spec.html</code></pre>
    </section>
  </main>
</div>
</body>
</html>"#,
        title = html_escape(&spec.project_name),
        toc = toc,
        runtime = html_escape(&runtime_label),
        overall_class = overall_class,
        overall_label = overall_label,
        passed = passed,
        total = total,
        stories_cnt = spec.stories.len(),
        pages_cnt = spec.pages.len(),
        apis_cnt = spec.api_routes.len(),
        logic_cnt = spec.logic_cases.len(),
        cov_pct = cov_pct,
        cov_section = if cov_rows.is_empty() {
            String::new()
        } else {
            format!(
                r#"<section><h2>Coverage Dimensions</h2><table><thead><tr><th>Dimension</th><th>Coverage</th><th>Details</th></tr></thead><tbody>{cov_rows}</tbody></table></section>"#
            )
        },
        stories_html = stories_html,
        apis_rows = apis_rows,
        logic_rows = logic_rows,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn living_markdown_and_html_render_cleanly() {
        let spec = ProjectSpec {
            project_name: "demo-app".to_string(),
            root_dir: ".".to_string(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![],
            ui_components: vec![],
            pages: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            stylesheets: vec![],
            env_vars: vec![],
            stories: vec![UserStorySpec {
                id: "story_demo".to_string(),
                title: "US-001 · Login <Admin>".to_string(),
                feature: "Auth".to_string(),
                description: Some("Verifies login".to_string()),
                target_kind: "page".to_string(),
                target: "/en/login".to_string(),
                target_file: Some("app/[lang]/login/page.tsx".to_string()),
                role: Some("guest".to_string()),
                env_overrides: BTreeMap::new(),
                props_json: None,
                steps: vec![StoryStep::Expect {
                    assertion: StoryAssertion::Text {
                        text: "Sign in".to_string(),
                        negated: false,
                    },
                }],
                cleanup: vec![],
                location: yanluo_ir::SourceLocation {
                    file: "app/[lang]/login/page.tsx".to_string(),
                    line: 1,
                    col: 1,
                },
            }],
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
            browser_report: None,
            external_report: None,
            coverage: None,
            overall_passed: true,
            primary_blame: None,
        };

        let md = generate_living_markdown(&state);
        assert!(md.contains("demo-app — Living Product Documentation"));
        assert!(md.contains("US-001 · Login <Admin>"));
        assert!(md.contains("@as guest"));

        let html = generate_living_html(&state);
        assert!(html.contains("<!doctype html>"));
        assert!(html.contains("US-001 · Login &lt;Admin&gt;"));
        assert!(html.contains("yanluo verify . --driver all --ci"));

        // Story lookup matches multi-browser suffixed IDs (::firefox / ::webkit / ::chromium)
        let mut state_ff = state;
        state_ff.browser_report = Some(DriverVerificationReport {
            driver: "yanluo-browser-driver".into(),
            passed: true,
            total_branches: 1,
            passed_branches: 1,
            failed_branches: 0,
            results: vec![BranchExecutionResult {
                scenario_id: "browser_story::story_demo::firefox".into(),
                flow_id: "story_demo".into(),
                component: "▶ US-001 · Login <Admin>".into(),
                outcome: "E2E Story · Firefox (guest)".into(),
                passed: true,
                blame: None,
                duration_ms: 120,
                observed: yanluo_driver_proto::ObservedUiState::default(),
                checks: vec![],
                trace: vec![],
            }],
        });
        let md_ff = generate_living_markdown(&state_ff);
        assert!(md_ff.contains("✅ VERIFIED"));
    }
}
