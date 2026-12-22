pub mod expr;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use yanluo_ir::{
    BlameLayer, Diagnostic, FunctionContract, HttpContract, InvariantKind, ProjectSpec, Severity,
    TypeKind, UiComponentSpec, UiExpectedEffect,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCheckReport {
    pub spec_valid: bool,
    pub ui_static_valid: bool,
    pub checked_functions: usize,
    pub checked_ui_components: usize,
    pub checked_invariants: usize,
    #[serde(default)]
    pub checked_http_contracts: usize,
    #[serde(default)]
    pub checked_api_routes: usize,
    pub diagnostics: Vec<Diagnostic>,
}

impl ModelCheckReport {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|d| d.severity == Severity::Error)
    }

    pub fn spec_errors(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error && d.blame == BlameLayer::SpecDefect)
            .count()
    }

    pub fn ui_static_errors(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error && d.blame == BlameLayer::UiStaticDefect)
            .count()
    }
}

/// Formally verifies the extracted `ProjectSpec` for internal consistency (`SPEC_DEFECT`: exhaustiveness,
/// contradiction SAT, invariant preservation, precondition consistency) as well as statically against the
/// JSX/TSX UI code (`UI_STATIC_DEFECT`) and Next.js API routes.
pub fn check_project(spec: &ProjectSpec) -> ModelCheckReport {
    let mut diagnostics = Vec::new();

    for func in &spec.functions {
        check_function_contract(spec, func, &mut diagnostics);
    }

    let mut invariant_count = 0;
    for state in &spec.states {
        invariant_count += state.invariants.len();
        check_state_invariants(spec, state, &mut diagnostics);
    }

    for comp in &spec.ui_components {
        if !comp.actions.is_empty() {
            check_ui_component(spec, comp, &mut diagnostics);
        }
    }

    for hc in &spec.http_contracts {
        check_http_contract(spec, hc, &mut diagnostics);
    }

    check_contract_drift(spec, &mut diagnostics);

    let spec_valid = !diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error && d.blame == BlameLayer::SpecDefect);
    let ui_static_valid = !diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error && d.blame == BlameLayer::UiStaticDefect);

    ModelCheckReport {
        spec_valid,
        ui_static_valid,
        checked_functions: spec.functions.len(),
        checked_ui_components: spec
            .ui_components
            .iter()
            .filter(|c| !c.actions.is_empty())
            .count(),
        checked_invariants: invariant_count,
        checked_http_contracts: spec.http_contracts.len(),
        checked_api_routes: spec.api_routes.len(),
        diagnostics,
    }
}

fn check_function_contract(
    spec: &ProjectSpec,
    func: &FunctionContract,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Unknown @param tags
    for p in &func.params {
        if let Some(unknown) = p.name.strip_prefix("__unknown__:") {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO004",
                    BlameLayer::SpecDefect,
                    format!(
                        "@param `{unknown}` in `{}` does not exist in the function signature",
                        func.name
                    ),
                )
                .with_location(func.location.clone()),
            );
        }
    }

    // Formal Precondition / @throws Consistency Check (YANLUO009)
    check_param_and_throw_consistency(func, diagnostics);

    let Some(ret) = &func.returns else { return };

    // Sync vs. Async Consistency
    if ret.is_async && !func.is_async {
        diagnostics.push(
            Diagnostic::error(
                "YANLUO001",
                BlameLayer::SpecDefect,
                format!(
                    "`{}` declares @returns.async, but is not an async function in code",
                    func.name
                ),
            )
            .with_location(func.location.clone()),
        );
    }

    // Duplicate Outcomes
    let mut seen_outcomes = BTreeSet::new();
    for o in &ret.outcomes {
        if !seen_outcomes.insert(o.name.clone()) {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO003",
                    BlameLayer::SpecDefect,
                    format!(
                        "Duplicate outcome `{}` in contract of `{}`",
                        o.name, func.name
                    ),
                )
                .with_location(func.location.clone()),
            );
        }
    }

    // Complexity Mirror Warning
    if ret.outcomes.len() > 7 {
        diagnostics.push(
            Diagnostic::warning(
                "YANLUO_COMPLEXITY",
                BlameLayer::SpecDefect,
                format!(
                    "`{}` has {} outcomes — the function may have too many responsibilities",
                    func.name,
                    ret.outcomes.len()
                ),
            )
            .with_location(func.location.clone()),
        );
    }

    // Exhaustiveness against TypeScript Discriminated Union
    if let Some(ret_ty_name) = &func.return_type {
        if let Some(type_def) = spec.find_type(ret_ty_name) {
            if let TypeKind::DiscriminatedUnion { variants, .. } = &type_def.kind {
                let ts_variants: BTreeSet<&str> =
                    variants.iter().map(|v| v.name.as_str()).collect();
                let doc_outcomes: BTreeSet<&str> =
                    ret.outcomes.iter().map(|o| o.name.as_str()).collect();

                for v in variants {
                    if !doc_outcomes.contains(v.name.as_str()) {
                        diagnostics.push(
                            Diagnostic::error(
                                "YANLUO002",
                                BlameLayer::SpecDefect,
                                format!(
                                    "TypeScript variant `{}` from `{ret_ty_name}` is missing in the @returns contract of `{}`",
                                    v.name, func.name
                                ),
                            )
                            .with_hint(format!(
                                "Add `{}` to the JSDoc of `{}` or remove the variant from `{ret_ty_name}`",
                                v.name, func.name
                            ))
                            .with_location(func.location.clone()),
                        );
                    }
                }

                for o in &ret.outcomes {
                    if !ts_variants.contains(o.name.as_str()) {
                        diagnostics.push(
                            Diagnostic::error(
                                "YANLUO002",
                                BlameLayer::SpecDefect,
                                format!(
                                    "Outcome `{}` in JSDoc of `{}` does not exist in TypeScript type `{ret_ty_name}`",
                                    o.name, func.name
                                ),
                            )
                            .with_location(func.location.clone()),
                        );
                    } else if let Some(variant) = variants.iter().find(|v| v.name == o.name) {
                        for field in &o.fields {
                            if !variant.fields.iter().any(|f| f.name == *field) {
                                diagnostics.push(
                                    Diagnostic::error(
                                        "YANLUO002",
                                        BlameLayer::SpecDefect,
                                        format!(
                                            "Field `{field}` in outcome `{}` does not exist on variant `{}` of `{ret_ty_name}`",
                                            o.name, variant.name
                                        ),
                                    )
                                    .with_location(func.location.clone()),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Formally checks via SAT/interval domains whether `@param` constraints are satisfiable and not
/// completely swallowed by a `@throws` condition (YANLUO009).
fn check_param_and_throw_consistency(
    func: &FunctionContract,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut param_exprs = Vec::new();
    for p in &func.params {
        if p.name.starts_with("__unknown__:") {
            continue;
        }
        let Some(constraint) = &p.constraint else {
            continue;
        };
        if let Some(normalized) = normalize_param_constraint(&p.name, constraint) {
            if let Ok(parsed) = expr::parse_expr(&normalized) {
                // Check self-satisfiability of this param constraint
                let domains = expr::collect_domains(std::slice::from_ref(&parsed), &BTreeMap::new());
                if !expr::is_satisfiable(std::slice::from_ref(&parsed), &domains, &BTreeMap::new())
                {
                    diagnostics.push(
                        Diagnostic::error(
                            "YANLUO009",
                            BlameLayer::SpecDefect,
                            format!(
                                "Contradictory @param constraint for `{}` in `{}`: `{constraint}` is unsatisfiable",
                                p.name, func.name
                            ),
                        )
                        .with_location(func.location.clone()),
                    );
                }
                param_exprs.push(parsed);
            }
        }
    }

    if param_exprs.is_empty() || func.throws.is_empty() {
        return;
    }

    // Valid execution requires ALL param constraints AND NOT(throw_i) for all throws!
    let mut non_throwing_conjunction = param_exprs.clone();
    let mut parsed_throws = Vec::new();
    for th in &func.throws {
        if let Ok(e) = expr::parse_expr(&th.condition) {
            parsed_throws.push((th.condition.clone(), e.clone()));
            non_throwing_conjunction.push(expr::Expr::Not(Box::new(e)));
        }
    }

    if !parsed_throws.is_empty() {
        let domains = expr::collect_domains(&non_throwing_conjunction, &BTreeMap::new());
        if !expr::is_satisfiable(&non_throwing_conjunction, &domains, &BTreeMap::new()) {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO009",
                    BlameLayer::SpecDefect,
                    format!(
                        "Contradiction between @param and @throws in `{}`: every valid input inevitably triggers a @throws case",
                        func.name
                    ),
                )
                .with_hint("Check boundary conditions (e.g. `>= 8` vs. `< 8`) in @param and @throws")
                .with_location(func.location.clone()),
            );
        }
    }
}

fn normalize_param_constraint(param: &str, constraint: &str) -> Option<String> {
    let trimmed = constraint.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("valid ") {
        return Some(format!("valid({param})"));
    }
    if trimmed.starts_with("length ") {
        let rewritten = trimmed.replace("length ", &format!("{param}.length "));
        return Some(rewritten);
    }
    if trimmed.contains(param) {
        return Some(trimmed.to_string());
    }
    None
}

fn check_state_invariants(
    spec: &ProjectSpec,
    state: &yanluo_ir::StateContract,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let field_names: BTreeSet<&str> = state.fields.iter().map(|f| f.name.as_str()).collect();
    let mut field_types = BTreeMap::new();
    for f in &state.fields {
        field_types.insert(f.name.clone(), f.ty.clone());
    }

    // Check route string union against actual Next.js pages if routes exist
    if !spec.pages.is_empty() {
        for f in &state.fields {
            if f.name == "route" {
                for part in f.ty.split('|') {
                    let clean = part.trim().trim_matches(&['"', '\''][..]);
                    if clean.starts_with('/') && !spec.has_matching_page(clean) {
                        diagnostics.push(
                            Diagnostic::warning(
                                "YANLUO007",
                                BlameLayer::SpecDefect,
                                format!(
                                    "State `{}` declares route `{clean}`, but no matching page exists for it",
                                    state.name
                                ),
                            )
                            .with_location(state.location.clone()),
                        );
                    }
                }
            }
        }
    }

    let mut always_exprs = Vec::new();

    for inv in &state.invariants {
        let mut matched_any = false;
        for f in &field_names {
            if inv.expression.contains(f) {
                matched_any = true;
                break;
            }
        }
        if !matched_any && !field_names.is_empty() {
            diagnostics.push(
                Diagnostic::warning(
                    "YANLUO007",
                    BlameLayer::SpecDefect,
                    format!(
                        "Invariant `{}` in state `{}` does not reference any state fields ({:?})",
                        inv.expression, state.name, field_names
                    ),
                )
                .with_location(inv.location.clone()),
            );
        }

        if inv.kind == InvariantKind::Always {
            if let Ok(parsed) = expr::parse_expr(&inv.expression) {
                always_exprs.push(parsed);
            }
        }
    }

    // YANLUO008: Exact finite-domain SAT check for @always invariants!
    if !always_exprs.is_empty() {
        let domains = expr::collect_domains(&always_exprs, &field_types);
        if !expr::is_satisfiable(&always_exprs, &domains, &BTreeMap::new()) {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO008",
                    BlameLayer::SpecDefect,
                    format!(
                        "Contradictory @always invariants in state `{}`: no state can satisfy all invariants simultaneously",
                        state.name
                    ),
                )
                .with_hint("Check for mutually exclusive @always rules in the state contract")
                .with_location(state.location.clone()),
            );
        }
    }
}

fn check_ui_component(
    spec: &ProjectSpec,
    comp: &UiComponentSpec,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Pre-parse all @always invariants across states for branch post-state verification (YANLUO010)
    let mut all_always = Vec::new();
    let mut state_field_types = BTreeMap::new();
    for st in &spec.states {
        for f in &st.fields {
            state_field_types.insert(f.name.clone(), f.ty.clone());
        }
        for inv in &st.invariants {
            if inv.kind == InvariantKind::Always {
                if let Ok(parsed) = expr::parse_expr(&inv.expression) {
                    all_always.push((st.name.clone(), inv.expression.clone(), parsed));
                }
            }
        }
    }
    let always_only: Vec<expr::Expr> = all_always.iter().map(|(_, _, e)| e.clone()).collect();
    let always_domains = expr::collect_domains(&always_only, &state_field_types);

    for action in &comp.actions {
        // 1. Spec-level checks (valid even for stubs!)
        let mut seen_branches = BTreeSet::new();
        let mut seen_branch_keys = BTreeSet::new();
        for br in &action.branches {
            seen_branches.insert(br.outcome.clone());
            let branch_key = if br.with_effects.is_empty() {
                br.outcome.clone()
            } else {
                let conds: Vec<String> = br
                    .with_effects
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect();
                format!("{}({})", br.outcome, conds.join(","))
            };
            if !seen_branch_keys.insert(branch_key.clone()) {
                diagnostics.push(
                    Diagnostic::error(
                        "YANLUO003",
                        BlameLayer::SpecDefect,
                        format!(
                            "Duplicate branch `{branch_key}` in @ui.action `{}` of `{}`",
                            action.trigger, comp.name
                        ),
                    )
                    .with_location(comp.location.clone()),
                );
            }

            // Verify route targets exist as pages (with dynamic Next.js route matching!)
            let mut branch_fixed = BTreeMap::new();
            for eff in &br.effects {
                match eff {
                    UiExpectedEffect::Route { path } => {
                        branch_fixed.insert("route".to_string(), expr::Val::Str(path.clone()));
                        if !spec.pages.is_empty() && !spec.has_matching_page(path) {
                            diagnostics.push(
                                Diagnostic::error(
                                    "YANLUO007",
                                    BlameLayer::SpecDefect,
                                    format!(
                                        "@ui.action `{}` in `{}` expects route `{path}`, but no matching page exists in the project",
                                        action.trigger, comp.name
                                    ),
                                )
                                .with_location(comp.location.clone()),
                            );
                        }
                    }
                    UiExpectedEffect::ShowSlot { slot, .. } if slot == "error" => {
                        branch_fixed.insert(
                            "last_error".to_string(),
                            expr::Val::Str("__error__".to_string()),
                        );
                    }
                    UiExpectedEffect::HideSlot { slot } if slot == "error" => {
                        branch_fixed.insert("last_error".to_string(), expr::Val::Null);
                    }
                    _ => {}
                }
            }

            // If this is an invalid/error branch that explicitly does NOT call the effect, user stays null
            if br.outcome == "invalid"
                || br.effects.iter().any(|e| matches!(e, UiExpectedEffect::NotCalled { .. }))
            {
                if state_field_types.contains_key("user") {
                    branch_fixed.insert("user".to_string(), expr::Val::Null);
                }
            }

            // YANLUO010: Does the branch's implied post-state violate any @always invariant?
            if !always_only.is_empty() && !branch_fixed.is_empty() {
                if !expr::is_satisfiable(&always_only, &always_domains, &branch_fixed) {
                    diagnostics.push(
                        Diagnostic::error(
                            "YANLUO010",
                            BlameLayer::SpecDefect,
                            format!(
                                "Branch `{}` in @ui.action `{}` of `{}` violates an @always system invariant (post-state {:?})",
                                br.outcome, action.trigger, comp.name, branch_fixed
                            ),
                        )
                        .with_hint("Check whether the expected UI effects (e.g. route + show error) contradict the @always rules")
                        .with_location(comp.location.clone()),
                    );
                }
            }
        }

        let target_fn = if let Some(target_name) = &action.target_function {
            match spec.find_function(target_name) {
                Some(f) => Some(f),
                None => {
                    diagnostics.push(
                        Diagnostic::error(
                            "YANLUO004",
                            BlameLayer::SpecDefect,
                            format!(
                                "@ui.action `{}` in `{}` references unknown contract `{target_name}`",
                                action.trigger, comp.name
                            ),
                        )
                        .with_location(comp.location.clone()),
                    );
                    None
                }
            }
        } else {
            None
        };

        // Check that @ui.action covers ALL outcomes of target_function
        if let Some(tf) = target_fn {
            if let Some(ret) = &tf.returns {
                for outcome in &ret.outcomes {
                    if !seen_branches.contains(&outcome.name) {
                        diagnostics.push(
                            Diagnostic::error(
                                "YANLUO005",
                                BlameLayer::SpecDefect,
                                format!(
                                    "@ui.action `{}` in `{}` does not handle outcome `{}` from `{}`",
                                    action.trigger, comp.name, outcome.name, tf.name
                                ),
                            )
                            .with_hint(format!(
                                "Add `{}: ...` to the @ui.action block of `{}`",
                                outcome.name, comp.name
                            ))
                            .with_location(comp.location.clone()),
                        );
                    }
                }
            }
            if !tf.throws.is_empty() && !seen_branches.contains("invalid") {
                diagnostics.push(
                    Diagnostic::warning(
                        "YANLUO005",
                        BlameLayer::SpecDefect,
                        format!(
                            "`{}` defines @throws error cases, but @ui.action `{}` in `{}` has no `invalid:` branch",
                            tf.name, action.trigger, comp.name
                        ),
                    )
                    .with_location(comp.location.clone()),
                );
            }
        }

        // 2. Static UI Code Checks (only once implemented, skipped for stubs!)
        if comp.is_stub {
            continue;
        }

        if comp.extracted_ui.triggers.is_empty() {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO101",
                    BlameLayer::UiStaticDefect,
                    format!(
                        "UI component `{}` declares @ui.action `{}`, but its JSX contains no triggerable element (<form onSubmit> or <button>)",
                        comp.name, action.trigger
                    ),
                )
                .with_location(comp.location.clone()),
            );
        }

        if let Some(tf) = target_fn {
            let target_lookup = tf.member_target.as_deref().unwrap_or(&tf.name);
            let called = comp.extracted_ui.called_functions.iter().any(|c| {
                c == &tf.name
                    || c == target_lookup
                    || c.ends_with(&format!(".{}", tf.name))
                    || c.ends_with(&format!(".{target_lookup}"))
            });
            if !called {
                diagnostics.push(
                    Diagnostic::error(
                        "YANLUO102",
                        BlameLayer::UiStaticDefect,
                        format!(
                            "UI component `{}` never calls the contract-bound function/effect `{}` in code",
                            comp.name, target_lookup
                        ),
                    )
                    .with_location(comp.location.clone()),
                );
            }

            // Check that every outcome from target_fn is handled in TSX (switch/if/helper)
            // Only enforce literal string matching for discriminated unions or non-JSON-payload outcomes
            // (Server Actions returning plain structs/void branch on fields like `res.addedCount > 0` rather than string tags).
            let is_discriminated_union = tf
                .return_type
                .as_ref()
                .and_then(|rt| spec.find_type(rt))
                .map(|td| matches!(td.kind, TypeKind::DiscriminatedUnion { .. }))
                .unwrap_or(false);
            if let Some(ret) = &tf.returns {
                for outcome in &ret.outcomes {
                    let is_json_payload_scenario = outcome
                        .detail
                        .as_deref()
                        .map(|d| d.trim().starts_with('{'))
                        .unwrap_or(false);
                    if (is_discriminated_union || (!tf.is_server_action && !is_json_payload_scenario))
                        && !comp.extracted_ui.handled_outcomes.contains(&outcome.name)
                    {
                        diagnostics.push(
                            Diagnostic::error(
                                "YANLUO103",
                                BlameLayer::UiStaticDefect,
                                format!(
                                    "Outcome `{}` from `{}` is not branched/handled in the UI code of `{}`",
                                    outcome.name, tf.name, comp.name
                                ),
                            )
                            .with_hint(format!(
                                "Check switch/if handling for `\"{}\"` in `{}`",
                                outcome.name, comp.module_path
                            ))
                            .with_location(comp.location.clone()),
                        );
                    }
                }
            }
        }

        // Check expected UI slots & router calls exist in TSX
        let expects_error_slot = action.branches.iter().any(|b| {
            b.effects
                .iter()
                .any(|e| matches!(e, UiExpectedEffect::ShowSlot { slot, .. } if slot == "error"))
        });
        if expects_error_slot && !comp.extracted_ui.alert_slots.iter().any(|s| s == "error") {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO104",
                    BlameLayer::UiStaticDefect,
                    format!(
                        "`{}` expects `show error`, but its JSX is missing an element with `role=\"alert\"`, `<Alert>`, or `data-slot=\"error\"`",
                        comp.name
                    ),
                )
                .with_location(comp.location.clone()),
            );
        }

        let expects_route = action.branches.iter().any(|b| {
            b.effects
                .iter()
                .any(|e| matches!(e, UiExpectedEffect::Route { .. }))
        });
        if expects_route && !comp.extracted_ui.uses_router {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO105",
                    BlameLayer::UiStaticDefect,
                    format!(
                        "`{}` expects a route redirect, but its code uses neither `useRouter()` nor `redirect()`",
                        comp.name
                    ),
                )
                .with_location(comp.location.clone()),
            );
        }

        if let Some(tf) = target_fn {
            // Note: react-hook-form `handleSubmit`, React 19 `useTransition` / `startTransition`,
            // `useActionState`, and `<form action={...}>` manage pending state automatically without `finally`!
            let has_managed_pending = comp.extracted_ui.called_functions.iter().any(|c| {
                c == "useForm"
                    || c.ends_with(".handleSubmit")
                    || c == "useTransition"
                    || c == "startTransition"
                    || c == "useActionState"
            }) || comp.extracted_ui.triggers.iter().any(|t| t.event == "action");
            if tf.is_async && !comp.extracted_ui.has_finally_reset && !has_managed_pending {
                diagnostics.push(
                    Diagnostic::warning(
                        "YANLUO106",
                        BlameLayer::UiStaticDefect,
                        format!(
                            "`{}` calls async `{}`, but has no `finally` block to reliably reset the loading state",
                            comp.name, tf.name
                        ),
                    )
                    .with_location(comp.location.clone()),
                );
            }
        }
    }
}

fn check_http_contract(
    spec: &ProjectSpec,
    hc: &HttpContract,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if hc.cases.is_empty() {
        diagnostics.push(
            Diagnostic::error(
                "YANLUO011",
                BlameLayer::SpecDefect,
                format!("@http contract `{}` defines no expected cases", hc.name),
            )
            .with_location(hc.location.clone()),
        );
        return;
    }

    if spec.api_routes.is_empty() {
        return;
    }

    match spec.find_api_route(&hc.path) {
        None => {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO011",
                    BlameLayer::SpecDefect,
                    format!(
                        "@http contract `{}` references `{}`, but no matching API route handler exists for it",
                        hc.name, hc.path
                    ),
                )
                .with_location(hc.location.clone()),
            );
        }
        Some(api_route) => {
            if !api_route.methods.iter().any(|m| m.eq_ignore_ascii_case(&hc.method)) {
                diagnostics.push(
                    Diagnostic::error(
                        "YANLUO011",
                        BlameLayer::BackendDefect,
                        format!(
                            "@http contract `{}` expects HTTP method `{}`, but `{}` only exports {:?}",
                            hc.name, hc.method, api_route.file_path, api_route.methods
                        ),
                    )
                    .with_location(hc.location.clone()),
                );
            }
            for case in &hc.cases {
                if !api_route.observed_statuses.is_empty()
                    && !api_route.observed_statuses.contains(&case.expected_status)
                {
                    diagnostics.push(
                        Diagnostic::warning(
                            "YANLUO012",
                            BlameLayer::BackendDefect,
                            format!(
                                "@http case `{}.{}` expects status {}, which was not found statically in `{}` (found: {:?})",
                                hc.name, case.name, case.expected_status, api_route.file_path, api_route.observed_statuses
                            ),
                        )
                        .with_location(hc.location.clone()),
                    );
                }
            }
        }
    }
}

fn parse_http_effect_target(raw: &str) -> Option<(&str, &str)> {
    let trimmed = raw.trim();
    let (method, path) = trimmed.split_once(' ')?;
    let m = method.trim();
    let p = path.trim();
    if matches!(m, "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS")
        && p.starts_with("/api/")
    {
        Some((m, p))
    } else {
        None
    }
}

/// Detects static contract drift between UI effects / `fetch()` calls and real
/// Next.js API route handlers (`app/api/**/route.ts`): missing routes, missing HTTP methods,
/// non-existent status codes, and mismatched JSON response fields.
fn check_contract_drift(spec: &ProjectSpec, diagnostics: &mut Vec<Diagnostic>) {
    if spec.api_routes.is_empty() {
        return;
    }

    // 1. Check declared @effect <METHOD> /api/... contracts against real route.ts handlers
    for func in &spec.functions {
        let target = func.member_target.as_deref().unwrap_or(&func.name);
        let Some((method, api_path)) = parse_http_effect_target(target) else {
            continue;
        };

        let Some(route) = spec.find_api_route(api_path) else {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO_DRIFT_ROUTE",
                    BlameLayer::BackendDefect,
                    format!(
                        "Contract drift: @effect `{method} {api_path}` points to a non-existent API route (`app/api/**/route.ts`)"
                    ),
                )
                .with_location(func.location.clone())
                .with_hint("Check whether the API route was renamed or deleted and update @effect or the UI calls accordingly"),
            );
            continue;
        };

        if !route.methods.iter().any(|m| m.eq_ignore_ascii_case(method)) {
            diagnostics.push(
                Diagnostic::error(
                    "YANLUO_DRIFT_METHOD",
                    BlameLayer::BackendDefect,
                    format!(
                        "Contract drift: @effect `{method} {api_path}` expects `{method}`, but `{}` only exports {:?}",
                        route.file_path, route.methods
                    ),
                )
                .with_location(func.location.clone()),
            );
        }

        // Cross-check mocked _yanluoHttp statuses and 2xx JSON response keys against real route.ts AST
        if let Some(ret) = &func.returns {
            let non_error_keys: BTreeSet<&str> = route
                .observed_json_keys
                .iter()
                .map(|s| s.as_str())
                .filter(|k| *k != "error")
                .collect();

            for out in &ret.outcomes {
                let Some(detail) = &out.detail else {
                    continue;
                };
                let Ok(val) = serde_json::from_str::<serde_json::Value>(detail.trim()) else {
                    continue;
                };
                let Some(http_obj) = val.get("_yanluoHttp").and_then(|v| v.as_object()) else {
                    continue;
                };
                if let Some(status) = http_obj.get("status").and_then(|v| v.as_u64()) {
                    let status_u16 = status as u16;
                    if status_u16 != 200
                        && !route.observed_statuses.contains(&status_u16)
                    {
                        diagnostics.push(
                            Diagnostic::warning(
                                "YANLUO_DRIFT_STATUS",
                                BlameLayer::BackendDefect,
                                format!(
                                    "Contract drift: @effect `{method} {api_path}` outcome `{}` mocks HTTP {}, but `{}` statically returns only {:?}",
                                    out.name, status_u16, route.file_path, route.observed_statuses
                                ),
                            )
                            .with_location(func.location.clone()),
                        );
                    }
                    if (200..300).contains(&status_u16) && !non_error_keys.is_empty() {
                        if let Some(body_obj) = http_obj.get("body").and_then(|v| v.as_object()) {
                            for k in body_obj.keys() {
                                if !non_error_keys.contains(k.as_str()) {
                                    diagnostics.push(
                                        Diagnostic::warning(
                                            "YANLUO_DRIFT_FIELD",
                                            BlameLayer::BackendDefect,
                                            format!(
                                                "Contract drift: UI stub `{method} {api_path}` ({}) expects JSON field `{k}`, which is not returned by `{}` (found: {:?})",
                                                out.name, route.file_path, non_error_keys
                                            ),
                                        )
                                        .with_location(func.location.clone()),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Check direct UI `fetch("/api/...")` calls against real route.ts files
    for comp in &spec.ui_components {
        for fc in &comp.extracted_ui.fetch_calls {
            let clean_url = fc.url.split('?').next().unwrap_or(&fc.url).trim();
            if !clean_url.starts_with("/api/")
                || clean_url.contains("${")
                || clean_url.contains('*')
                || clean_url.ends_with('/')
            {
                continue;
            }
            match spec.find_api_route(clean_url) {
                None => {
                    diagnostics.push(
                        Diagnostic::error(
                            "YANLUO_DRIFT_ROUTE",
                            BlameLayer::BackendDefect,
                            format!(
                                "Contract drift: UI component `<{} />` calls `fetch(\"{} {}\")`, but no matching API route exists",
                                comp.name, fc.method, clean_url
                            ),
                        )
                        .with_location(comp.location.clone()),
                    );
                }
                Some(route) => {
                    if !fc.method.is_empty()
                        && !route.methods.iter().any(|m| m.eq_ignore_ascii_case(&fc.method))
                    {
                        diagnostics.push(
                            Diagnostic::error(
                                "YANLUO_DRIFT_METHOD",
                                BlameLayer::BackendDefect,
                                format!(
                                    "Contract drift: UI component `<{} />` sends `{} {}`, but `{}` only exports {:?}",
                                    comp.name, fc.method, clean_url, route.file_path, route.methods
                                ),
                            )
                            .with_location(comp.location.clone()),
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use yanluo_ir::*;

    fn make_base_spec() -> ProjectSpec {
        let mut types = BTreeMap::new();
        types.insert(
            "RegisterResult".into(),
            TypeDef {
                name: "RegisterResult".into(),
                kind: TypeKind::DiscriminatedUnion {
                    discriminant: "kind".into(),
                    variants: vec![
                        UnionVariant {
                            name: "ok".into(),
                            fields: vec![FieldDef {
                                name: "userId".into(),
                                ty: "string".into(),
                                optional: false,
                            }],
                        },
                        UnionVariant {
                            name: "weak_password".into(),
                            fields: vec![FieldDef {
                                name: "reason".into(),
                                ty: "string".into(),
                                optional: false,
                            }],
                        },
                    ],
                },
                location: None,
            },
        );
        ProjectSpec {
            project_name: "self-test".into(),
            root_dir: ".".into(),
            types,
            states: vec![],
            functions: vec![FunctionContract {
                name: "registerUser".into(),
                doc: None,
                module_path: "src/lib/auth.ts".into(),
                is_async: true,
                is_stub: false,
                is_server_action: false,
                is_default_export: false,
                member_target: None,
                params: vec![],
                return_type: Some("RegisterResult".into()),
                throws: vec![],
                returns: Some(ReturnContract {
                    is_async: true,
                    within_ms: Some(2000),
                    outcomes: vec![OutcomeSpec {
                        name: "ok".into(),
                        fields: vec!["userId".into()],
                        detail: None,
                    }],
                }),
                assumes: vec![],
                location: SourceLocation {
                    file: "src/lib/auth.ts".into(),
                    line: 1,
                    col: 1,
                },
            }],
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
        }
    }

    #[test]
    fn catches_missing_union_variant_as_spec_defect() {
        let spec = make_base_spec();
        let report = check_project(&spec);
        assert!(!report.spec_valid);
        assert!(report.diagnostics.iter().any(|d| {
            d.code == "YANLUO002"
                && d.blame == BlameLayer::SpecDefect
                && d.message.contains("weak_password")
        }));
    }

    #[test]
    fn catches_unhandled_outcome_in_ui_code_as_ui_static_defect() {
        let mut spec = make_base_spec();
        spec.functions[0]
            .returns
            .as_mut()
            .unwrap()
            .outcomes
            .push(OutcomeSpec {
                name: "weak_password".into(),
                fields: vec!["reason".into()],
                detail: None,
            });
        spec.ui_components.push(UiComponentSpec {
            name: "RegisterForm".into(),
            doc: None,
            module_path: "src/app/register/RegisterForm.tsx".into(),
            is_client: true,
            is_stub: false,
            is_default_export: false,
            is_exported: true,
            props: vec![],
            actions: vec![UiActionContract {
                trigger: "submit".into(),
                target_function: Some("registerUser".into()),
                branches: vec![
                    UiBranchExpectation {
                        outcome: "ok".into(),
                        with_effects: BTreeMap::new(),
                        effects: vec![UiExpectedEffect::Route {
                            path: "/dashboard".into(),
                        }],
                    },
                    UiBranchExpectation {
                        outcome: "weak_password".into(),
                        with_effects: BTreeMap::new(),
                        effects: vec![UiExpectedEffect::ShowSlot {
                            slot: "error".into(),
                            contains_field: Some("reason".into()),
                        }],
                    },
                ],
            }],
            extracted_ui: ExtractedUiMap {
                inputs: vec![],
                triggers: vec![UiTriggerElement {
                    element: "form".into(),
                    event: "onSubmit".into(),
                    handler: Some("handleSubmit".into()),
                    button_type: Some("submit".into()),
                }],
                alert_slots: vec!["error".into()],
                called_functions: vec!["registerUser".into()],
                handled_outcomes: vec!["ok".into()],
                router_targets: vec!["/dashboard".into()],
                uses_router: true,
                has_try_catch: true,
                has_finally_reset: true,
                fetch_calls: vec![],
                member_calls: vec![],
                imported_modules: vec![],
            },
            location: SourceLocation {
                file: "src/app/register/RegisterForm.tsx".into(),
                line: 10,
                col: 1,
            },
        });

        let report = check_project(&spec);
        assert!(report.spec_valid);
        assert!(!report.ui_static_valid);
        assert!(report.diagnostics.iter().any(|d| {
            d.code == "YANLUO103"
                && d.blame == BlameLayer::UiStaticDefect
                && d.message.contains("weak_password")
        }));
    }

    #[test]
    fn catches_contradictory_always_invariants_as_yanluo008() {
        let mut spec = make_base_spec();
        spec.functions.clear();
        spec.states.push(StateContract {
            name: "Session".into(),
            doc: None,
            fields: vec![
                FieldDef {
                    name: "route".into(),
                    ty: "\"/register\" | \"/dashboard\"".into(),
                    optional: false,
                },
                FieldDef {
                    name: "user".into(),
                    ty: "string | null".into(),
                    optional: false,
                },
            ],
            invariants: vec![
                InvariantRule {
                    kind: InvariantKind::Always,
                    expression: r#"user != null"#.into(),
                    within_ms: None,
                    location: SourceLocation {
                        file: "s.ts".into(),
                        line: 1,
                        col: 1,
                    },
                },
                InvariantRule {
                    kind: InvariantKind::Always,
                    expression: r#"user == null"#.into(),
                    within_ms: None,
                    location: SourceLocation {
                        file: "s.ts".into(),
                        line: 2,
                        col: 1,
                    },
                },
            ],
            location: SourceLocation {
                file: "s.ts".into(),
                line: 1,
                col: 1,
            },
        });

        let report = check_project(&spec);
        assert!(!report.spec_valid);
        assert!(report.diagnostics.iter().any(|d| d.code == "YANLUO008"));
    }

    #[test]
    fn catches_branch_violating_always_invariant_as_yanluo010() {
        let mut spec = make_base_spec();
        spec.functions[0]
            .returns
            .as_mut()
            .unwrap()
            .outcomes
            .push(OutcomeSpec {
                name: "weak_password".into(),
                fields: vec!["reason".into()],
                detail: None,
            });
        spec.states.push(StateContract {
            name: "Session".into(),
            doc: None,
            fields: vec![
                FieldDef {
                    name: "route".into(),
                    ty: "\"/register\" | \"/dashboard\"".into(),
                    optional: false,
                },
                FieldDef {
                    name: "last_error".into(),
                    ty: "string | null".into(),
                    optional: false,
                },
            ],
            invariants: vec![InvariantRule {
                kind: InvariantKind::Always,
                expression: r#"route == "/dashboard" => last_error == null"#.into(),
                within_ms: None,
                location: SourceLocation {
                    file: "s.ts".into(),
                    line: 1,
                    col: 1,
                },
            }],
            location: SourceLocation {
                file: "s.ts".into(),
                line: 1,
                col: 1,
            },
        });
        spec.ui_components.push(UiComponentSpec {
            name: "RegisterForm".into(),
            doc: None,
            module_path: "src/app/register/RegisterForm.tsx".into(),
            is_client: true,
            is_stub: true,
            is_default_export: false,
            is_exported: true,
            props: vec![],
            actions: vec![UiActionContract {
                trigger: "submit".into(),
                target_function: Some("registerUser".into()),
                branches: vec![
                    UiBranchExpectation {
                        outcome: "ok".into(),
                        with_effects: BTreeMap::new(),
                        effects: vec![
                            UiExpectedEffect::Route {
                                path: "/dashboard".into(),
                            },
                            UiExpectedEffect::ShowSlot {
                                slot: "error".into(),
                                contains_field: None,
                            },
                        ],
                    },
                    UiBranchExpectation {
                        outcome: "weak_password".into(),
                        with_effects: BTreeMap::new(),
                        effects: vec![UiExpectedEffect::ShowSlot {
                            slot: "error".into(),
                            contains_field: None,
                        }],
                    },
                ],
            }],
            extracted_ui: ExtractedUiMap::default(),
            location: SourceLocation {
                file: "r.tsx".into(),
                line: 1,
                col: 1,
            },
        });

        let report = check_project(&spec);
        assert!(!report.spec_valid);
        assert!(report.diagnostics.iter().any(|d| d.code == "YANLUO010"));
    }

    #[test]
    fn catches_contradictory_param_and_throws_as_yanluo009() {
        let mut spec = make_base_spec();
        spec.functions[0].returns.as_mut().unwrap().outcomes.push(OutcomeSpec {
            name: "weak_password".into(),
            fields: vec!["reason".into()],
            detail: None,
        });
        spec.functions[0].params.push(ParamSpec {
            name: "password".into(),
            ts_type: "string".into(),
            constraint: Some("length >= 8".into()),
        });
        spec.functions[0].throws.push(ThrowSpec {
            error_type: None,
            condition: "password.length >= 8".into(),
        });

        let report = check_project(&spec);
        assert!(!report.spec_valid);
        assert!(report.diagnostics.iter().any(|d| d.code == "YANLUO009"));
    }

    #[test]
    fn catches_ui_api_contract_drift() {
        let mut spec = make_base_spec();
        spec.functions[0].returns.as_mut().unwrap().outcomes.push(OutcomeSpec {
            name: "weak_password".into(),
            fields: vec!["reason".into()],
            detail: None,
        });
        spec.api_routes.push(ApiRouteSpec {
            route: "/api/decks".into(),
            file_path: "app/api/decks/route.ts".into(),
            methods: vec!["GET".into()],
            observed_statuses: vec![200, 401],
            observed_error_codes: vec![],
            observed_json_keys: vec!["decks".into(), "error".into()],
            requires_auth: true,
            has_rate_limit: false,
            uses_validation: false,
            method_schemas: vec![],
            location: SourceLocation {
                file: "app/api/decks/route.ts".into(),
                line: 1,
                col: 1,
            },
        });
        spec.functions.push(FunctionContract {
            name: "GET /api/decks".into(),
            doc: None,
            module_path: "__fetch__".into(),
            is_async: true,
            is_stub: false,
            is_server_action: false,
            is_default_export: false,
            member_target: Some("GET /api/decks".into()),
            params: vec![],
            return_type: None,
            throws: vec![],
            returns: Some(ReturnContract {
                is_async: true,
                within_ms: Some(1000),
                outcomes: vec![
                    OutcomeSpec {
                        name: "ok".into(),
                        fields: vec![],
                        detail: Some(r#"{ "_yanluoHttp": { "status": 200, "body": { "wrongField": [] } } }"#.into()),
                    },
                    OutcomeSpec {
                        name: "conflict".into(),
                        fields: vec![],
                        detail: Some(r#"{ "_yanluoHttp": { "status": 409, "body": { "error": "Conflict" } } }"#.into()),
                    },
                ],
            }),
            assumes: vec![],
            location: SourceLocation {
                file: "app/api/decks/route.ts".into(),
                line: 10,
                col: 1,
            },
        });
        spec.functions.push(FunctionContract {
            name: "DELETE /api/decks".into(),
            doc: None,
            module_path: "__fetch__".into(),
            is_async: true,
            is_stub: false,
            is_server_action: false,
            is_default_export: false,
            member_target: Some("DELETE /api/decks".into()),
            params: vec![],
            return_type: None,
            throws: vec![],
            returns: None,
            assumes: vec![],
            location: SourceLocation {
                file: "comp.tsx".into(),
                line: 5,
                col: 1,
            },
        });

        let report = check_project(&spec);
        assert!(report.diagnostics.iter().any(|d| d.code == "YANLUO_DRIFT_METHOD"));
        assert!(report.diagnostics.iter().any(|d| d.code == "YANLUO_DRIFT_STATUS"));
        assert!(report.diagnostics.iter().any(|d| d.code == "YANLUO_DRIFT_FIELD"));
    }
}
