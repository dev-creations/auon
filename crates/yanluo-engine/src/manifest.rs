use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

use yanluo_driver_proto::{
    BranchManifest, ComponentMountEntry, EffectFieldDef, EffectKind, EffectOutcomeDef,
    ExecutableBranchScenario, InterceptedEffect, RouteEntry,
};
use yanluo_ir::{FieldDef, ProjectSpec, TypeKind, UiComponentSpec};

pub fn build_manifest(spec: &ProjectSpec) -> BranchManifest {
    build_manifest_for_components(spec, &[])
}

/// Builds the deterministic `BranchManifest`.
/// When `component_filter` is set or the project contains `async` RSC pages, the
/// selected/annotated client components are made directly mountable with type-synthesized props
/// without pulling server-only code (`prisma`, `next/headers`, `fs`) into the browser bundle.
pub fn build_manifest_for_components(
    spec: &ProjectSpec,
    component_filter: &[String],
) -> BranchManifest {
    build_manifest_with_options(spec, component_filter, None, None, &BTreeMap::new())
}

pub fn build_manifest_with_options(
    spec: &ProjectSpec,
    component_filter: &[String],
    component_file: Option<&str>,
    selected_page_file: Option<&str>,
    env_overrides: &BTreeMap<String, String>,
) -> BranchManifest {
    let routes: Vec<RouteEntry> = spec
        .pages
        .iter()
        .map(|p| RouteEntry {
            route: p.route.clone(),
            file_path: p.file_path.clone(),
            component_name: p.component_name.clone(),
            is_async_rsc: p.is_async_rsc,
            dynamic_params: p.dynamic_params.clone(),
        })
        .collect();

    let selected_page = selected_page_file.and_then(|fp| {
        routes
            .iter()
            .find(|r| r.file_path.eq_ignore_ascii_case(fp) || r.route.eq_ignore_ascii_case(fp))
            .cloned()
    });

    let has_async_rsc_pages = routes.iter().any(|r| r.is_async_rsc);

    // Determine which client components should be mounted directly
    let mut components = Vec::new();
    let mut mount_candidates: Vec<&UiComponentSpec> = Vec::new();

    if selected_page.is_some() {
        // Full-page mode: mount the selected Next.js page directly (incl. async RSC + nested client components)
    } else if !component_filter.is_empty() || component_file.is_some() {
        for comp in &spec.ui_components {
            if !comp.is_exported {
                continue;
            }
            let name_match = component_filter.is_empty()
                || component_filter
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&comp.name));
            let file_match = component_file
                .map(|cf| comp.module_path.eq_ignore_ascii_case(cf))
                .unwrap_or(true);
            if name_match && file_match {
                mount_candidates.push(comp);
            }
        }
        // Fallback: if exact name match had no exported match, allow any exported match by file only or non-exported match
        if mount_candidates.is_empty() && !component_filter.is_empty() {
            for comp in &spec.ui_components {
                if component_filter
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&comp.name))
                {
                    mount_candidates.push(comp);
                }
            }
        }
    } else if has_async_rsc_pages || routes.is_empty() {
        // Prefer annotated exported client components; if none, pick top interactive exported client components
        let annotated: Vec<&UiComponentSpec> = spec
            .ui_components
            .iter()
            .filter(|c| c.is_client && c.is_exported && !c.actions.is_empty())
            .collect();
        if !annotated.is_empty() {
            mount_candidates = annotated;
        } else {
            mount_candidates = spec
                .ui_components
                .iter()
                .filter(|c| {
                    c.is_client
                        && c.is_exported
                        && (!c.extracted_ui.inputs.is_empty()
                            || !c.extracted_ui.fetch_calls.is_empty())
                })
                .take(8)
                .collect();
        }
    }

    let mut comp_route_map: BTreeMap<String, String> = BTreeMap::new();
    let mut seen_routes: BTreeSet<String> = BTreeSet::new();
    for comp in &mount_candidates {
        let base_route = if has_async_rsc_pages || !component_filter.is_empty() || component_file.is_some() {
            format!("/__component/{}", comp.name)
        } else {
            route_for_component(spec, comp).unwrap_or_else(|| format!("/__component/{}", comp.name))
        };
        let mut synth_route = base_route.clone();
        let mut dup = 2usize;
        while !seen_routes.insert(synth_route.clone()) {
            synth_route = format!("{base_route}_{dup}");
            dup += 1;
        }
        let props = synthesize_component_props(spec, &comp.props);
        let detected_fetches: Vec<String> = comp
            .extracted_ui
            .fetch_calls
            .iter()
            .map(|f| format!("{} {}", f.method, f.url))
            .collect();
        comp_route_map.insert(format!("{}::{}", comp.module_path, comp.name), synth_route.clone());
        comp_route_map.entry(comp.name.clone()).or_insert_with(|| synth_route.clone());
        components.push(ComponentMountEntry {
            name: comp.name.clone(),
            file_path: comp.module_path.clone(),
            route: synth_route,
            is_default_export: comp.is_default_export,
            props,
            has_contracts: !comp.actions.is_empty(),
            inputs: comp.extracted_ui.inputs.iter().map(|i| i.name.clone()).collect(),
            detected_fetches,
            detected_members: comp.extracted_ui.member_calls.clone(),
        });
    }

    // Pick default route: selected full page, else first directly-mounted component, else first annotated page route
    let default_route = if let Some(sp) = &selected_page {
        sp.route.clone()
    } else if let Some(first_comp) = components.first() {
        first_comp.route.clone()
    } else {
        spec.ui_components
            .iter()
            .find(|c| !c.actions.is_empty())
            .and_then(|c| route_for_component(spec, c))
            .or_else(|| routes.first().map(|r| r.route.clone()))
            .unwrap_or_else(|| "/".to_string())
    };

    // Build intercepted effects from annotated functions + auto-discovered fetch/auth boundaries on mounted components
    let mut effects = Vec::new();
    let mut seen_effects = BTreeSet::new();

    for func in &spec.functions {
        let Some(ret) = &func.returns else { continue };
        let (kind, member_path, http_method, url_pattern) = classify_effect_target(func);
        let (discriminant, type_variants) = func
            .return_type
            .as_ref()
            .and_then(|rt| spec.find_type(rt))
            .and_then(|td| match &td.kind {
                TypeKind::DiscriminatedUnion {
                    discriminant,
                    variants,
                } => Some((discriminant.clone(), variants.clone())),
                _ => None,
            })
            .unwrap_or_else(|| ("kind".to_string(), Vec::new()));

        let mut outcomes = Vec::new();
        for o in &ret.outcomes {
            let mut field_defs = Vec::new();
            let mut payload_obj = build_symbolic_payload(
                kind,
                &discriminant,
                &o.name,
                &o.fields,
                o.detail.as_deref(),
                &type_variants,
                &mut field_defs,
            );
            // If detail specifies explicit JSON override, parse it directly!
            if let Some(detail) = &o.detail {
                if detail.trim().starts_with('{') {
                    if let Ok(parsed_json) = serde_json::from_str::<Value>(detail.trim()) {
                        payload_obj = parsed_json;
                    }
                }
            }
            outcomes.push(EffectOutcomeDef {
                name: o.name.clone(),
                fields: field_defs,
                symbolic_payload: payload_obj,
            });
        }

        seen_effects.insert(func.name.clone());
        effects.push(InterceptedEffect {
            function_name: func.name.clone(),
            module_path: func.module_path.clone(),
            kind,
            member_path,
            http_method,
            url_pattern,
            discriminant,
            within_ms: ret.within_ms,
            outcomes,
        });
    }

    // Auto-discover fetch & client-proxy effects for mounted components when not explicitly contracted yet
    for comp in &mount_candidates {
        for fc in &comp.extracted_ui.fetch_calls {
            let key = format!("{} {}", fc.method, fc.url);
            if seen_effects.insert(key.clone()) {
                let outcomes = synthesize_discovered_fetch_outcomes(spec, &fc.url);
                effects.push(InterceptedEffect {
                    function_name: key,
                    module_path: "__fetch__".to_string(),
                    kind: EffectKind::Fetch,
                    member_path: None,
                    http_method: Some(fc.method.clone()),
                    url_pattern: Some(fc.url.clone()),
                    discriminant: "status".to_string(),
                    within_ms: Some(2000),
                    outcomes,
                });
            }
        }

        // Auto-discover imported client proxy calls (e.g., `authClient.signIn.email`)
        for mc in &comp.extracted_ui.member_calls {
            let root = mc.split('.').next().unwrap_or("");
            if !is_likely_effect_client(root, mc) {
                continue;
            }
            if let Some(imp) = comp
                .extracted_ui
                .imported_modules
                .iter()
                .find(|m| m.local_name == root)
            {
                if seen_effects.insert(mc.clone()) {
                    effects.push(InterceptedEffect {
                        function_name: mc.clone(),
                        module_path: imp.source.clone(),
                        kind: EffectKind::MemberProxy,
                        member_path: Some(mc.clone()),
                        http_method: None,
                        url_pattern: None,
                        discriminant: "kind".to_string(),
                        within_ms: Some(2000),
                        outcomes: vec![
                            EffectOutcomeDef {
                                name: "ok".into(),
                                fields: vec![],
                                symbolic_payload: json!({ "data": { "user": { "id": "«ok.userId»", "appRole": "USER" } }, "error": null }),
                            },
                            EffectOutcomeDef {
                                name: "error".into(),
                                fields: vec![EffectFieldDef {
                                    name: "message".into(),
                                    ty: "string".into(),
                                    symbolic_value: json!("«error.message»"),
                                }],
                                symbolic_payload: json!({ "data": null, "error": { "code": "INVALID_CREDENTIALS", "message": "«error.message»" } }),
                            },
                        ],
                    });
                }
            }
        }
    }

    // Build executable branch scenarios for every @ui.action (filtered by component_filter if specified)
    let mut scenarios = Vec::new();
    let mut flow_seq = 0usize;

    for comp in &spec.ui_components {
        if !component_filter.is_empty()
            && !component_filter
                .iter()
                .any(|f| f.eq_ignore_ascii_case(&comp.name))
        {
            continue;
        }
        if let Some(cf) = component_file {
            if !comp.module_path.eq_ignore_ascii_case(cf) {
                continue;
            }
        }
        let comp_route = comp_route_map
            .get(&format!("{}::{}", comp.module_path, comp.name))
            .or_else(|| comp_route_map.get(&comp.name))
            .cloned()
            .or_else(|| route_for_component(spec, comp))
            .unwrap_or_else(|| default_route.clone());

        for action in &comp.actions {
            let target_eff = action.target_function.as_ref().and_then(|name| {
                effects.iter().find(|e| {
                    &e.function_name == name
                        || e.member_path.as_deref() == Some(name.as_str())
                        || matches!(
                            (&e.http_method, &e.url_pattern),
                            (Some(m), Some(u)) if format!("{m} {u}") == *name
                        )
                })
            });

            let mut valid_inputs = synthesize_valid_inputs(comp);
            if valid_inputs.is_empty() {
                if let Some(tf_name) = &action.target_function {
                    if let Some(tf) = spec.find_function(tf_name) {
                        for p in &tf.params {
                            if p.name.starts_with("__unknown__:") {
                                continue;
                            }
                            let val = if p.name.to_lowercase().contains("email") {
                                "ada@example.com".to_string()
                            } else if p.name.to_lowercase().contains("pass") {
                                "ValidPass!99".to_string()
                            } else {
                                format!("sample_{}", p.name)
                            };
                            valid_inputs.insert(p.name.clone(), val);
                        }
                    }
                }
            }

            for br in &action.branches {
                if br.outcome == "invalid" {
                    let invalid_sets = synthesize_invalid_input_sets(comp, &valid_inputs);
                    for (suffix, inputs) in invalid_sets {
                        flow_seq += 1;
                        scenarios.push(ExecutableBranchScenario {
                            id: format!("{}::{}::invalid_{}", comp.name, action.trigger, suffix),
                            flow_id: format!("flow_{flow_seq:03}_{}_invalid_{suffix}", comp.name.to_lowercase()),
                            component: comp.name.clone(),
                            route: comp_route.clone(),
                            trigger: action.trigger.clone(),
                            outcome: format!("invalid ({suffix})"),
                            target_effect: action.target_function.clone(),
                            inputs,
                            injected_outcome: None,
                            injected_payload: None,
                            effect_overrides: BTreeMap::new(),
                            check_race_condition: false,
                            expectations: br.effects.clone(),
                        });
                    }
                    continue;
                }

                let injected_payload = target_eff
                    .and_then(|e| e.outcomes.iter().find(|o| o.name == br.outcome))
                    .map(|o| o.symbolic_payload.clone());

                let mut effect_overrides = BTreeMap::new();
                for (eff_name, out_name) in &br.with_effects {
                    if let Some(sec_eff) = effects.iter().find(|e| {
                        &e.function_name == eff_name || e.member_path.as_deref() == Some(eff_name.as_str())
                    }) {
                        if let Some(sec_out) = sec_eff.outcomes.iter().find(|o| &o.name == out_name) {
                            effect_overrides.insert(eff_name.clone(), sec_out.symbolic_payload.clone());
                            continue;
                        }
                    }
                    // Fallback symbolic override when secondary effect wasn't declared with explicit outcomes
                    let fallback = if out_name == "ok" {
                        json!({ "data": { "user": { "id": "«ok.userId»", "appRole": "USER" } }, "error": null })
                    } else {
                        json!({ "data": null, "error": { "code": out_name, "message": format!("«{out_name}.message»") } })
                    };
                    effect_overrides.insert(eff_name.clone(), fallback);
                }

                let branch_label = if br.with_effects.is_empty() {
                    br.outcome.clone()
                } else {
                    let conds: Vec<String> = br
                        .with_effects
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect();
                    format!("{} ({})", br.outcome, conds.join(", "))
                };
                let branch_slug = branch_label
                    .chars()
                    .map(|c| if c.is_alphanumeric() { c } else { '_' })
                    .collect::<String>();

                flow_seq += 1;
                scenarios.push(ExecutableBranchScenario {
                    id: format!("{}::{}::{branch_slug}", comp.name, action.trigger),
                    flow_id: format!("flow_{flow_seq:03}_{}_{branch_slug}", comp.name.to_lowercase()),
                    component: comp.name.clone(),
                    route: comp_route.clone(),
                    trigger: action.trigger.clone(),
                    outcome: branch_label,
                    target_effect: action.target_function.clone(),
                    inputs: valid_inputs.clone(),
                    injected_outcome: Some(br.outcome.clone()),
                    injected_payload,
                    effect_overrides,
                    // Run P6 double-submit race check on the primary `ok` async branch!
                    check_race_condition: br.outcome == "ok" && br.with_effects.is_empty() && target_eff.is_some(),
                    expectations: br.effects.clone(),
                });
            }
        }
    }

    let mut env_vars = BTreeMap::new();
    env_vars.insert("NODE_ENV".to_string(), "development".to_string());
    for ev in &spec.env_vars {
        if !ev.is_secret {
            if let Some(val) = &ev.default_value {
                env_vars.insert(ev.name.clone(), val.clone());
            }
        }
    }
    for (k, v) in env_overrides {
        env_vars.insert(k.clone(), v.clone());
    }

    // Resolve `target_file` for every User Story so story runners can mount components or pages unambiguously
    let mut stories = Vec::new();
    for st in &spec.stories {
        let mut resolved = st.clone();
        if resolved.target_file.is_none() {
            if resolved.target_kind == "page" {
                if let Some(p) = spec.pages.iter().find(|p| {
                    p.route.eq_ignore_ascii_case(&resolved.target)
                        || p.file_path.eq_ignore_ascii_case(&resolved.target)
                }) {
                    resolved.target_file = Some(p.file_path.clone());
                }
            } else if let Some(c) = spec
                .ui_components
                .iter()
                .find(|c| c.is_exported && c.name.eq_ignore_ascii_case(&resolved.target))
            {
                resolved.target_file = Some(c.module_path.clone());
            }
        }
        stories.push(resolved);
    }

    BranchManifest {
        project_name: spec.project_name.clone(),
        root_dir: spec.root_dir.clone(),
        default_route,
        stylesheets: spec.stylesheets.clone(),
        routes,
        selected_page,
        components,
        effects,
        scenarios,
        env_vars,
        stories,
        logic_cases: spec.logic_cases.clone(),
        api_routes: spec.api_routes.clone(),
        http_contracts: spec.http_contracts.clone(),
        config: None,
        runtime: spec.runtime.clone(),
    }
}

fn classify_effect_target(
    func: &yanluo_ir::FunctionContract,
) -> (EffectKind, Option<String>, Option<String>, Option<String>) {
    if let Some(target) = &func.member_target {
        for method in ["GET ", "POST ", "PUT ", "PATCH ", "DELETE "] {
            if let Some(url) = target.strip_prefix(method) {
                return (
                    EffectKind::Fetch,
                    None,
                    Some(method.trim().to_string()),
                    Some(url.trim().to_string()),
                );
            }
        }
        if target.starts_with('/') {
            return (
                EffectKind::Fetch,
                None,
                Some("GET".to_string()),
                Some(target.clone()),
            );
        }
        if target.contains('.') {
            return (EffectKind::MemberProxy, Some(target.clone()), None, None);
        }
    }
    (EffectKind::Function, None, None, None)
}

fn is_likely_effect_client(root: &str, full_call: &str) -> bool {
    let r = root.to_lowercase();
    let f = full_call.to_lowercase();
    let last_seg = full_call.rsplit('.').next().unwrap_or("");
    // React hooks like `authClient.useSession` are synchronous render hooks, not async effect boundaries
    if last_seg.starts_with("use")
        && last_seg
            .chars()
            .nth(3)
            .map(|c| c.is_ascii_uppercase())
            .unwrap_or(false)
    {
        return false;
    }
    (r.contains("client") || r.contains("api") || r.contains("service") || r == "authclient")
        && !f.starts_with("form.")
        && !f.starts_with("router.")
}

fn synthesize_discovered_fetch_outcomes(spec: &ProjectSpec, url: &str) -> Vec<EffectOutcomeDef> {
    let mut outcomes = vec![EffectOutcomeDef {
        name: "ok".into(),
        fields: vec![],
        symbolic_payload: json!({ "_yanluoHttp": { "status": 200, "body": { "status": "ok", "ok": true } } }),
    }];

    if let Some(api) = spec.find_api_route(url) {
        for code in &api.observed_error_codes {
            let status = match code.as_str() {
                "rate_limited" => 429,
                "unavailable" => 503,
                "failed" | "unexpected" => 500,
                _ => 400,
            };
            outcomes.push(EffectOutcomeDef {
                name: code.clone(),
                fields: vec![],
                symbolic_payload: json!({
                    "_yanluoHttp": {
                        "status": status,
                        "body": { "error": { "code": code, "message": format!("«{code}.message»") } }
                    }
                }),
            });
        }
    }

    if !outcomes.iter().any(|o| o.name == "network_error") {
        outcomes.push(EffectOutcomeDef {
            name: "network_error".into(),
            fields: vec![],
            symbolic_payload: json!({ "_yanluoHttp": { "networkError": true } }),
        });
    }

    outcomes
}

fn build_symbolic_payload(
    kind: EffectKind,
    discriminant: &str,
    outcome_name: &str,
    outcome_fields: &[String],
    detail: Option<&str>,
    type_variants: &[yanluo_ir::UnionVariant],
    field_defs: &mut Vec<EffectFieldDef>,
) -> Value {
    if kind == EffectKind::Fetch {
        if outcome_name == "network_error" {
            return json!({ "_yanluoHttp": { "networkError": true } });
        }
        if outcome_name == "ok" {
            let mut body = Map::new();
            body.insert("status".into(), json!("ok"));
            for fname in outcome_fields {
                let sym = symbolic_value(outcome_name, fname, "string");
                body.insert(fname.clone(), sym.clone());
                field_defs.push(EffectFieldDef {
                    name: fname.clone(),
                    ty: "string".into(),
                    symbolic_value: sym,
                });
            }
            return json!({ "_yanluoHttp": { "status": 200, "body": body } });
        }
        let status = match outcome_name {
            "rate_limited" => 429,
            "unavailable" => 503,
            "unauthorized" => 401,
            "forbidden" => 403,
            "not_found" => 404,
            "failed" | "server_error" => 500,
            _ => 400,
        };
        let msg = detail.unwrap_or("«error.message»");
        return json!({
            "_yanluoHttp": {
                "status": status,
                "body": { "error": { "code": outcome_name, "message": msg } }
            }
        });
    }

    if kind == EffectKind::MemberProxy {
        if outcome_name == "ok" {
            let mut data_obj = Map::new();
            for fname in outcome_fields {
                let sym = symbolic_value(outcome_name, fname, "string");
                data_obj.insert(fname.clone(), sym.clone());
                field_defs.push(EffectFieldDef {
                    name: fname.clone(),
                    ty: "string".into(),
                    symbolic_value: sym,
                });
            }
            if data_obj.is_empty() {
                data_obj.insert("user".into(), json!({ "id": "«ok.userId»", "appRole": "USER" }));
            }
            return json!({ "data": data_obj, "error": null });
        }
        return json!({
            "data": null,
            "error": { "code": outcome_name, "message": format!("«{outcome_name}.message»") }
        });
    }

    let mut payload_obj = Map::new();
    payload_obj.insert(discriminant.to_string(), Value::String(outcome_name.to_string()));

    if let Some(variant) = type_variants.iter().find(|v| v.name == outcome_name) {
        for vf in &variant.fields {
            let sym = symbolic_value(outcome_name, &vf.name, &vf.ty);
            payload_obj.insert(vf.name.clone(), sym.clone());
            field_defs.push(EffectFieldDef {
                name: vf.name.clone(),
                ty: vf.ty.clone(),
                symbolic_value: sym,
            });
        }
    } else {
        for fname in outcome_fields {
            let sym = symbolic_value(outcome_name, fname, "string");
            payload_obj.insert(fname.clone(), sym.clone());
            field_defs.push(EffectFieldDef {
                name: fname.clone(),
                ty: "string".to_string(),
                symbolic_value: sym,
            });
        }
    }

    Value::Object(payload_obj)
}

/// Synthesizes type-conforming symbolic props from TypeScript types (e.g. `NewsLetterFormLabels`, `LoginFormProps`).
fn synthesize_component_props(spec: &ProjectSpec, fields: &[FieldDef]) -> BTreeMap<String, Value> {
    let mut map = BTreeMap::new();
    for f in fields {
        if f.name.starts_with("__props_ref__:") {
            continue;
        }
        let clean = f.ty.trim();
        let is_primitive = matches!(clean, "string" | "boolean" | "bool" | "number");
        // Omit function/callback props (not JSON-serializable) and optional non-primitive props so component defaults apply
        if clean.contains("=>") {
            continue;
        }
        if f.optional && !is_primitive {
            continue;
        }
        map.insert(f.name.clone(), synthesize_prop_value(spec, &f.name, &f.ty, 0));
    }
    map
}

fn synthesize_prop_value(spec: &ProjectSpec, name: &str, ty: &str, depth: usize) -> Value {
    if depth > 4 {
        return json!(format!("«{name}»"));
    }
    let clean = ty.trim();
    let lower = name.to_lowercase();

    if clean == "boolean" || clean == "bool" {
        if lower.contains("requireadmin") || lower.contains("disabled") {
            return json!(false);
        }
        return json!(true);
    }
    if clean == "number" {
        return json!(42);
    }
    if clean == "string" || clean == "Locale" {
        if lower == "locale" || lower == "lang" || clean == "Locale" {
            return json!("en");
        }
        if lower.contains("href") {
            return json!("/en/privacy");
        }
        if lower.contains("url") {
            return json!("/en/dashboard");
        }
        return json!(format!("«{name}»"));
    }
    if clean == "ReactNode" || clean == "React.ReactNode" {
        return json!(format!("«{name}»"));
    }
    if clean == "string[]" || clean == "Array<string>" {
        return json!([format!("«{name}[0]»"), format!("«{name}[1]»")]);
    }
    if clean == "number[]" || clean == "Array<number>" {
        return json!([1, 2]);
    }
    if clean.ends_with("[]") || clean.starts_with("Array<") || clean.starts_with("readonly ") {
        return json!([]);
    }
    // Inline object type literal e.g. `{ searchPlaceholder: string; items: string[] }`
    if clean.starts_with('{') && clean.ends_with('}') {
        let inner = &clean[1..clean.len() - 1];
        let mut obj = Map::new();
        for part in split_top_level_ts_fields(inner) {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((raw_k, raw_t)) = trimmed.split_once(':') {
                let k = raw_k.trim().trim_end_matches('?').trim().trim_matches(&['"', '\''][..]);
                let t = raw_t.trim();
                if !k.is_empty() && !t.contains("=>") {
                    let sub_name = format!("{name}.{k}");
                    obj.insert(k.to_string(), synthesize_prop_value(spec, &sub_name, t, depth + 1));
                }
            }
        }
        return Value::Object(obj);
    }
    // Inline string literal union e.g. `"inline" | "expandable"`
    if clean.contains('|') && clean.contains('"') {
        if let Some(first) = clean.split('|').next().map(|s| s.trim().trim_matches(&['"', '\''][..])) {
            if !first.is_empty() && !first.contains('{') && first != "null" && first != "undefined" {
                return json!(first);
            }
        }
    }
    if let Some(td) = spec.find_type(clean) {
        match &td.kind {
            TypeKind::Interface { fields } => {
                let mut obj = Map::new();
                for sub in fields {
                    let sub_name = format!("{name}.{}", sub.name);
                    let val = if sub.ty.trim() == "string" && sub.name.to_lowercase().contains("href") {
                        json!("/en/privacy")
                    } else if sub.ty.trim() == "string" {
                        json!(format!("«{sub_name}»"))
                    } else {
                        synthesize_prop_value(spec, &sub_name, &sub.ty, depth + 1)
                    };
                    obj.insert(sub.name.clone(), val);
                }
                return Value::Object(obj);
            }
            TypeKind::DiscriminatedUnion { discriminant, variants } => {
                if let Some(first) = variants.first() {
                    let mut obj = Map::new();
                    obj.insert(discriminant.clone(), json!(first.name));
                    for sub in &first.fields {
                        obj.insert(
                            sub.name.clone(),
                            synthesize_prop_value(spec, &sub.name, &sub.ty, depth + 1),
                        );
                    }
                    return Value::Object(obj);
                }
            }
            TypeKind::StringUnion { values } => {
                if let Some(first) = values.first() {
                    return json!(first);
                }
            }
            _ => {}
        }
    }
    json!(format!("«{name}»"))
}

fn split_top_level_ts_fields(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut brace = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut angle = 0usize;
    for ch in s.chars() {
        match ch {
            '{' => { brace += 1; cur.push(ch); }
            '}' => { brace = brace.saturating_sub(1); cur.push(ch); }
            '(' => { paren += 1; cur.push(ch); }
            ')' => { paren = paren.saturating_sub(1); cur.push(ch); }
            '[' => { bracket += 1; cur.push(ch); }
            ']' => { bracket = bracket.saturating_sub(1); cur.push(ch); }
            '<' => { angle += 1; cur.push(ch); }
            '>' => { angle = angle.saturating_sub(1); cur.push(ch); }
            ';' | ',' | '\n' if brace == 0 && paren == 0 && bracket == 0 && angle == 0 => {
                if !cur.trim().is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    parts
}

fn route_for_component(spec: &ProjectSpec, comp: &UiComponentSpec) -> Option<String> {
    if let Some(page) = spec.pages.iter().find(|p| {
        p.imported_components.iter().any(|c| c == &comp.name) || p.file_path == comp.module_path
    }) {
        return Some(page.route.clone());
    }
    for prefix in ["src/app/", "app/"] {
        if let Some(rest) = comp.module_path.strip_prefix(prefix) {
            if let Some((dir, _)) = rest.rsplit_once('/') {
                let cleaned_segs: Vec<&str> = dir
                    .split('/')
                    .filter(|s| !s.is_empty() && !(s.starts_with('(') && s.ends_with(')')) && !s.starts_with('_'))
                    .collect();
                let candidate = if cleaned_segs.is_empty() {
                    "/".to_string()
                } else {
                    format!("/{}", cleaned_segs.join("/"))
                };
                if spec.pages.iter().any(|p| p.route == candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn symbolic_value(outcome: &str, field: &str, ty: &str) -> Value {
    let clean = ty.trim();
    if clean == "number" {
        json!(42)
    } else if clean == "boolean" {
        json!(true)
    } else if clean.ends_with("[]") || clean.starts_with("Array<") {
        json!([format!("«{outcome}.{field}[0]»")])
    } else {
        json!(format!("«{outcome}.{field}»"))
    }
}

fn synthesize_valid_inputs(comp: &UiComponentSpec) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for inp in &comp.extracted_ui.inputs {
        let val = if inp.input_type == "email" || inp.name.to_lowercase().contains("email") {
            "ada@example.com".to_string()
        } else if inp.input_type == "password" || inp.name.to_lowercase().contains("pass") {
            let min = inp.min_length.unwrap_or(8).max(12);
            "ValidPass!99".chars().cycle().take(min).collect()
        } else {
            format!("sample_{}", inp.name)
        };
        map.insert(inp.name.clone(), val);
    }
    map
}

fn synthesize_invalid_input_sets(
    comp: &UiComponentSpec,
    valid: &BTreeMap<String, String>,
) -> Vec<(String, BTreeMap<String, String>)> {
    let mut sets = Vec::new();
    for inp in &comp.extracted_ui.inputs {
        if inp.input_type == "email" || inp.name.to_lowercase().contains("email") {
            let mut m = valid.clone();
            m.insert(inp.name.clone(), "invalid@nodot".to_string());
            sets.push(("email".to_string(), m));
        } else if inp.input_type == "password" || inp.name.to_lowercase().contains("pass") {
            let mut m = valid.clone();
            let short_len = inp.min_length.unwrap_or(8).saturating_sub(3).max(2);
            m.insert(inp.name.clone(), "x".repeat(short_len));
            sets.push(("password".to_string(), m));
        }
    }
    if sets.is_empty() {
        let mut m = valid.clone();
        for v in m.values_mut() {
            *v = String::new();
        }
        sets.push(("empty".to_string(), m));
    }
    sets
}
