use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use std::collections::{BTreeMap, BTreeSet};

use yanluo_ir::{
    ApiRouteSpec, DetectedFetchCall, ExtractedUiMap, FieldDef, FunctionContract, ImportedSymbol,
    PageRoute, ParamSpec, ProjectSpec, SourceLocation, StateContract, TypeDef, TypeKind,
    UiComponentSpec, UiInputField, UiTriggerElement, UnionVariant,
};

use crate::jsdoc::parse_jsdoc;
use crate::runtimes::{RuntimeOptions, RuntimePlugin};
use crate::AnalyzeError;

pub fn analyze_file(rel_path: &str, source: &str, spec: &mut ProjectSpec) -> Result<(), AnalyzeError> {
    let default_rt = crate::runtimes::nextjs::NextJsRuntimePlugin;
    let default_opts = RuntimeOptions::default();
    analyze_file_with_runtime(rel_path, source, spec, &default_rt, &default_opts)
}

pub fn analyze_file_with_runtime(
    rel_path: &str,
    source: &str,
    spec: &mut ProjectSpec,
    runtime_plugin: &dyn RuntimePlugin,
    runtime_opts: &RuntimeOptions,
) -> Result<(), AnalyzeError> {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(rel_path).unwrap_or_else(|_| {
        if rel_path.ends_with(".tsx") {
            SourceType::tsx()
        } else {
            SourceType::ts()
        }
    });

    let ret = Parser::new(&allocator, source, source_type).parse();
    if !ret.diagnostics.is_empty() {
        let msg = ret
            .diagnostics
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(AnalyzeError::Parse {
            file: rel_path.to_string(),
            message: msg,
        });
    }

    let program = &ret.program;
    let is_client = program
        .directives
        .iter()
        .any(|d| d.directive.as_str() == "use client");
    let is_server_file = program
        .directives
        .iter()
        .any(|d| d.directive.as_str() == "use server");

    let mut imported_components = Vec::new();
    let mut imported_modules = Vec::new();
    let mut dynamic_imports = Vec::new();
    let mut default_component_name: Option<String> = None;
    let mut default_is_async = false;
    let mut named_reexports: BTreeSet<String> = BTreeSet::new();

    // Collect file-level helper string comparisons (e.g. `resolveNewsletterErrorMessage`)
    let mut file_helper_outcomes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Track API route handler details if this is a Next.js `route.ts`
    let api_route_path = nextjs_api_route(rel_path);
    let mut api_methods: BTreeSet<String> = BTreeSet::new();
    let mut api_statuses: BTreeSet<u16> = BTreeSet::new();
    let mut api_error_codes: BTreeSet<String> = BTreeSet::new();
    let mut api_json_keys: BTreeSet<String> = BTreeSet::new();

    // First pass: imports, types, helpers, dynamic imports
    for stmt in &program.body {
        match stmt {
            Statement::ImportDeclaration(imp) => {
                let src_mod = imp.source.value.display().to_string();
                if let Some(specifiers) = &imp.specifiers {
                    for sp in specifiers {
                        let (local_name, imported_name, is_def) = match sp {
                            ImportDeclarationSpecifier::ImportSpecifier(s) => (
                                s.local.name.to_string(),
                                s.imported.name().to_string(),
                                false,
                            ),
                            ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => (
                                s.local.name.to_string(),
                                "default".to_string(),
                                true,
                            ),
                            ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => (
                                s.local.name.to_string(),
                                "*".to_string(),
                                false,
                            ),
                        };
                        if local_name
                            .chars()
                            .next()
                            .map(|c| c.is_uppercase())
                            .unwrap_or(false)
                        {
                            imported_components.push(local_name.clone());
                        }
                        imported_modules.push(ImportedSymbol {
                            local_name,
                            imported_name,
                            source: src_mod.clone(),
                            is_default: is_def,
                        });
                    }
                }
            }
            Statement::VariableDeclaration(var_decl) => {
                collect_dynamic_imports_from_var(var_decl, source, &mut dynamic_imports, &mut imported_components);
            }
            Statement::FunctionDeclaration(func) => {
                if let (Some(id), Some(body)) = (&func.id, &func.body) {
                    let mut set = BTreeSet::new();
                    collect_string_outcomes_in_stmts(&body.statements, &mut set);
                    if !set.is_empty() {
                        file_helper_outcomes.insert(id.name.to_string(), set);
                    }
                }
            }
            _ => {}
        }
    }

    let ui_start_idx = spec.ui_components.len();
    let stories_start_idx = spec.stories.len();
    let mut consumed_comment_starts: BTreeSet<usize> = BTreeSet::new();

    for stmt in &program.body {
        let stmt_start = stmt.span().start as usize;
        let leading_jsdoc = find_leading_jsdoc_with_offset(source, &program.comments, stmt_start);
        if let Some((_, _, cstart)) = &leading_jsdoc {
            consumed_comment_starts.insert(*cstart);
        }
        let leading_pair = leading_jsdoc.as_ref().map(|(raw, ln, _)| (raw.clone(), *ln));

        if let Some((raw, jline)) = &leading_pair {
            let parsed = parse_jsdoc(raw, rel_path, *jline);
            for hc in parsed.http_contracts {
                spec.http_contracts.push(hc);
            }
            for st in parsed.stories {
                spec.stories.push(st);
            }
        }

        match stmt {
            Statement::TSTypeAliasDeclaration(decl) => {
                extract_type_alias(rel_path, source, decl, spec);
            }
            Statement::TSInterfaceDeclaration(decl) => {
                extract_interface(rel_path, source, decl, leading_pair.as_ref(), spec);
            }
            Statement::FunctionDeclaration(func) => {
                extract_function_or_component(
                    rel_path,
                    source,
                    func,
                    is_client,
                    is_server_file,
                    false,
                    false,
                    leading_pair.as_ref(),
                    &imported_modules,
                    spec,
                );
            }
            Statement::VariableDeclaration(var_decl) => {
                extract_var_components_or_functions(
                    rel_path,
                    source,
                    var_decl,
                    is_client,
                    is_server_file,
                    false,
                    leading_pair.as_ref(),
                    &imported_modules,
                    spec,
                );
            }
            Statement::ExportDeclaration(exp) => {
                match &exp.declaration {
                    Declaration::TSTypeAliasDeclaration(d) => {
                        extract_type_alias(rel_path, source, d, spec);
                    }
                    Declaration::TSInterfaceDeclaration(d) => {
                        extract_interface(rel_path, source, d, leading_pair.as_ref(), spec);
                    }
                    Declaration::FunctionDeclaration(f) => {
                        if api_route_path.is_some() {
                            if let Some(id) = &f.id {
                                let m = id.name.as_str();
                                if is_http_method(m) {
                                    api_methods.insert(m.to_string());
                                    if let Some(body) = &f.body {
                                        collect_api_route_facts(
                                            &body.statements,
                                            source,
                                            &mut api_statuses,
                                            &mut api_error_codes,
                                            &mut api_json_keys,
                                        );
                                    }
                                }
                            }
                        }
                        extract_function_or_component(
                            rel_path,
                            source,
                            f,
                            is_client,
                            is_server_file,
                            false,
                            true,
                            leading_pair.as_ref(),
                            &imported_modules,
                            spec,
                        );
                    }
                    Declaration::VariableDeclaration(v) => {
                        if api_route_path.is_some() {
                            for d in &v.declarations {
                                if let BindingPattern::BindingIdentifier(bi) = &d.id {
                                    let m = bi.name.as_str();
                                    if is_http_method(m) {
                                        api_methods.insert(m.to_string());
                                        if let Some(init) = &d.init {
                                            collect_api_route_facts_expr(
                                                init,
                                                source,
                                                &mut api_statuses,
                                                &mut api_error_codes,
                                                &mut api_json_keys,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                        extract_var_components_or_functions(
                            rel_path,
                            source,
                            v,
                            is_client,
                            is_server_file,
                            true,
                            leading_pair.as_ref(),
                            &imported_modules,
                            spec,
                        );
                    }
                    _ => {}
                }
            }
            Statement::ExportNamedDeclaration(exp) => {
                for sp in &exp.specifiers {
                    named_reexports.insert(sp.local.name().to_string());
                }
            }
            Statement::ExportDefaultDeclaration(exp) => {
                match &exp.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                        if let Some(id) = &f.id {
                            default_component_name = Some(id.name.to_string());
                        }
                        default_is_async = f.r#async;
                        extract_function_or_component(
                            rel_path,
                            source,
                            f,
                            is_client,
                            is_server_file,
                            true,
                            true,
                            leading_pair.as_ref(),
                            &imported_modules,
                            spec,
                        );
                    }
                    ExportDefaultDeclarationKind::Identifier(id) => {
                        named_reexports.insert(id.name.to_string());
                        default_component_name = Some(id.name.to_string());
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    // Also parse standalone & in-function comments (`/** ... */`, `/* ... */`, and grouped `// ...`
    // placed at the end of functions/pages/handlers) without duplicating leading JSDoc blocks.
    let consumed_lines: BTreeSet<usize> = consumed_comment_starts
        .iter()
        .map(|&off| line_col(source, off).0)
        .collect();
    let fn_spans = crate::native_comments::extract_function_spans(
        source,
        crate::native_comments::CommentLang::JsTs,
    );
    let native_blocks = crate::native_comments::extract_comment_blocks(
        source,
        crate::native_comments::CommentLang::JsTs,
    );
    for blk in &native_blocks {
        if consumed_lines.contains(&blk.start_line)
            || !crate::native_comments::contains_yanluo_tag(&blk.raw)
        {
            continue;
        }
        let line = blk.start_line;
        let parsed = parse_jsdoc(&blk.raw, rel_path, line);
        if !parsed.has_contracts() {
            continue;
        }
        let loc = SourceLocation {
            file: rel_path.to_string(),
            line,
            col: 1,
        };
        let enclosing_fn =
            crate::native_comments::find_associated_function(blk, &fn_spans, source);

        for hc in parsed.http_contracts {
            spec.http_contracts.push(hc);
        }
        for mut st in parsed.stories {
            if st.target.is_empty() {
                if let Some(encl) = enclosing_fn {
                    if let Some(route) = &encl.route {
                        st.target_kind = "page".to_string();
                        st.target = route.clone();
                    }
                }
            }
            spec.stories.push(st);
        }
        if !parsed.logic_cases.is_empty() {
            if let Some(encl) = enclosing_fn {
                for lc in parsed.logic_cases {
                    spec.logic_cases.push(yanluo_ir::LogicCaseSpec {
                        function_name: encl.name.clone(),
                        module_path: rel_path.to_string(),
                        case_name: lc.case_name,
                        args_json: lc.args_json,
                        expected_json: lc.expected_json,
                        expected_throws: lc.expected_throws,
                        location: lc.location,
                    });
                }
            }
        }
        if let Some(eff_target) = parsed.effect_target {
            let is_fetch = eff_target.starts_with("GET ")
                || eff_target.starts_with("POST ")
                || eff_target.starts_with("PUT ")
                || eff_target.starts_with("PATCH ")
                || eff_target.starts_with("DELETE ")
                || eff_target.starts_with('/');
            let module_path = if is_fetch {
                "__fetch__".to_string()
            } else {
                rel_path.to_string()
            };
            let is_async = parsed.returns.as_ref().map(|r| r.is_async).unwrap_or(true);
            let params = parsed
                .param_constraints
                .iter()
                .map(|(n, c)| ParamSpec {
                    name: n.clone(),
                    ts_type: "string".to_string(),
                    constraint: Some(c.clone()),
                })
                .collect();
            spec.functions.push(FunctionContract {
                name: eff_target.clone(),
                doc: parsed.doc,
                module_path,
                is_async,
                is_stub: false,
                is_server_action: is_server_file,
                is_default_export: false,
                member_target: Some(eff_target),
                params,
                return_type: None,
                throws: parsed.throws,
                returns: parsed.returns,
                assumes: parsed.assumes,
                location: loc,
            });
        }
    }

    // Mark re-exported components (`export { Foo }` / `export default Foo`) as exported
    for comp in &mut spec.ui_components[ui_start_idx..] {
        if named_reexports.contains(&comp.name) {
            comp.is_exported = true;
            if default_component_name.as_deref() == Some(comp.name.as_str()) {
                comp.is_default_export = true;
            }
        }
        // Resolve file-local `__props_ref__:<Name>` (e.g. `type Props = { ... }`) immediately
        // before later files with the same local type name (`Props`) overwrite `spec.types`!
        let mut resolved_props = Vec::new();
        for p in &comp.props {
            if let Some(ref_name) = p.name.strip_prefix("__props_ref__:") {
                if let Some(td) = spec.types.get(ref_name) {
                    if td.location.as_ref().map(|l| l.file.as_str()) == Some(rel_path) {
                        if let TypeKind::Interface { fields } = &td.kind {
                            resolved_props.extend(fields.clone());
                            continue;
                        }
                    }
                }
            }
            resolved_props.push(p.clone());
        }
        comp.props = resolved_props;
    }

    // Propagate helper-function outcomes into UI components in this file that call those helpers
    if !file_helper_outcomes.is_empty() {
        for comp in &mut spec.ui_components[ui_start_idx..] {
            let mut extra = BTreeSet::new();
            for called in &comp.extracted_ui.called_functions {
                if let Some(outcomes) = file_helper_outcomes.get(called) {
                    for o in outcomes {
                        extra.insert(o.clone());
                    }
                }
            }
            if !extra.is_empty() {
                let mut existing: BTreeSet<String> =
                    comp.extracted_ui.handled_outcomes.iter().cloned().collect();
                existing.extend(extra);
                comp.extracted_ui.handled_outcomes = existing.into_iter().collect();
            }
        }
    }

    // Next.js App Router page detection (`src/app/**/page.tsx` or `app/**/page.tsx`)
    let routes_enabled = runtime_opts.is_module_enabled(crate::runtimes::nextjs::MODULE_APP_ROUTER_ROUTES);
    let mut detected_page_route: Option<String> = None;
    if routes_enabled {
        if let Some((route, dynamic_params)) = nextjs_page_route(rel_path) {
            detected_page_route = Some(route.clone());
            spec.pages.push(PageRoute {
                route,
                file_path: rel_path.to_string(),
                component_name: default_component_name,
                imported_components,
                dynamic_imports,
                dynamic_params,
                is_async_rsc: default_is_async && !is_client,
                is_client,
            });
        }
    }

    // Co-Location: Resolve `@story` blocks placed directly inside a `page.tsx` without needing `@target`!
    for st in &mut spec.stories[stories_start_idx..] {
        if st.target.is_empty() {
            if let Some(ref pg_route) = detected_page_route {
                st.target_kind = "page".to_string();
                st.target = pg_route.clone();
                st.target_file = Some(rel_path.to_string());
            } else {
                st.target_file = Some(rel_path.to_string());
            }
        } else if st.target_file.is_none() && detected_page_route.as_deref() == Some(st.target.as_str()) {
            st.target_file = Some(rel_path.to_string());
        }
        if st.feature == "General" {
            st.feature = infer_story_feature_from_path(&st.target, rel_path);
        }
    }

    // Next.js App Router API Route detection (`app/api/**/route.ts` or `src/app/api/**/route.ts`)
    if routes_enabled {
        if let Some(route) = api_route_path {
            if !api_methods.is_empty() {
                if api_statuses.is_empty() {
                    api_statuses.insert(200);
                }
                let requires_auth = api_statuses.contains(&401)
                    || source.contains("getSession")
                    || source.contains("requireApiUserId")
                    || source.contains("requireAdmin")
                    || source.contains("requireAuth");
                let has_rate_limit = api_statuses.contains(&429)
                    || source.contains("createRateLimiter")
                    || source.contains("Retry-After");
                let uses_validation = api_statuses.contains(&400)
                    || source.contains("safeParse")
                    || source.contains("z.object");
                let method_schemas = runtime_plugin.extract_api_method_schemas(
                    &route,
                    source,
                    program,
                    runtime_opts,
                );
                spec.api_routes.push(ApiRouteSpec {
                    route,
                    file_path: rel_path.to_string(),
                    methods: api_methods.into_iter().collect(),
                    observed_statuses: api_statuses.into_iter().collect(),
                    observed_error_codes: api_error_codes.into_iter().collect(),
                    observed_json_keys: api_json_keys.into_iter().collect(),
                    requires_auth,
                    has_rate_limit,
                    uses_validation,
                    method_schemas,
                    location: SourceLocation {
                        file: rel_path.to_string(),
                        line: 1,
                        col: 1,
                    },
                });
            }
        }
    }

    Ok(())
}

/// Analyzes an external, non-invasive contract overlay file (e.g. for third-party/unmodified repos).
/// Links `@ui.component`, `@effect`, `@http`, `@state` to already discovered project artifacts.
pub fn analyze_overlay_file(
    rel_path: &str,
    source: &str,
    spec: &mut ProjectSpec,
) -> Result<(), AnalyzeError> {
    let allocator = Allocator::default();
    let source_type = SourceType::ts();
    let ret = Parser::new(&allocator, source, source_type).parse();
    if !ret.diagnostics.is_empty() {
        let msg = ret
            .diagnostics
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(AnalyzeError::Parse {
            file: rel_path.to_string(),
            message: msg,
        });
    }

    let program = &ret.program;

    // First extract any declared types & interfaces (incl. @state) from overlay
    for stmt in &program.body {
        let stmt_start = stmt.span().start as usize;
        let leading_jsdoc = find_leading_jsdoc(source, &program.comments, stmt_start);
        match stmt {
            Statement::TSTypeAliasDeclaration(decl) => {
                extract_type_alias(rel_path, source, decl, spec);
            }
            Statement::TSInterfaceDeclaration(decl) => {
                extract_interface(rel_path, source, decl, leading_jsdoc.as_ref(), spec);
            }
            Statement::ExportDeclaration(exp) => match &exp.declaration {
                Declaration::TSTypeAliasDeclaration(d) => {
                    extract_type_alias(rel_path, source, d, spec);
                }
                Declaration::TSInterfaceDeclaration(d) => {
                    extract_interface(rel_path, source, d, leading_jsdoc.as_ref(), spec);
                }
                _ => {}
            },
            _ => {}
        }
    }

    // Parse EVERY JSDoc block in the overlay file (allows standalone /** @ui.component ... */ blocks!)
    for c in &program.comments {
        if !c.is_block() {
            continue;
        }
        let raw = &source[c.span.start as usize..c.span.end as usize];
        if !raw.starts_with("/**") {
            continue;
        }
        let (line, col) = line_col(source, c.span.start as usize);
        let parsed = parse_jsdoc(raw, rel_path, line);
        let loc = SourceLocation {
            file: rel_path.to_string(),
            line,
            col,
        };

        for hc in parsed.http_contracts {
            spec.http_contracts.push(hc);
        }
        for st in parsed.stories {
            spec.stories.push(st);
        }

        if let Some(eff_target) = parsed.effect_target {
            let inferred_module = infer_module_for_effect(spec, &eff_target)
                .unwrap_or_else(|| "__virtual_effect__".to_string());
            let is_async = parsed
                .returns
                .as_ref()
                .map(|r| r.is_async)
                .unwrap_or(true);
            let params = parsed
                .param_constraints
                .iter()
                .map(|(n, c)| ParamSpec {
                    name: n.clone(),
                    ts_type: "string".to_string(),
                    constraint: Some(c.clone()),
                })
                .collect();

            spec.functions.push(FunctionContract {
                name: eff_target.clone(),
                doc: parsed.doc.clone(),
                module_path: inferred_module,
                is_async,
                is_stub: false,
                is_server_action: false,
                is_default_export: false,
                member_target: Some(eff_target),
                params,
                return_type: None,
                throws: parsed.throws.clone(),
                returns: parsed.returns.clone(),
                assumes: parsed.assumes.clone(),
                location: loc.clone(),
            });
        }

        if let Some(comp_name) = parsed.ui_component_target {
            if let Some(existing) = spec.ui_components.iter_mut().find(|u| u.name == comp_name) {
                if existing.doc.is_none() {
                    existing.doc = parsed.doc.clone();
                }
                existing.actions.extend(parsed.ui_actions);
            } else {
                spec.ui_components.push(UiComponentSpec {
                    name: comp_name,
                    doc: parsed.doc.clone(),
                    module_path: rel_path.to_string(),
                    is_client: true,
                    is_stub: true,
                    is_default_export: false,
                    is_exported: true,
                    props: Vec::new(),
                    actions: parsed.ui_actions,
                    extracted_ui: ExtractedUiMap::default(),
                    location: loc,
                });
            }
        }
    }

    Ok(())
}

/// Resolves prop references such as `__ref__:LoginFormProps` once all project files have been parsed.
pub fn resolve_component_props(spec: &mut ProjectSpec) {
    let types_snapshot = spec.types.clone();
    for comp in &mut spec.ui_components {
        let mut expanded = Vec::new();
        for p in &comp.props {
            if let Some(ref_name) = p.name.strip_prefix("__props_ref__:") {
                if let Some(td) = types_snapshot.get(ref_name) {
                    if let TypeKind::Interface { fields } = &td.kind {
                        expanded.extend(fields.clone());
                        continue;
                    }
                }
            } else {
                expanded.push(p.clone());
            }
        }
        comp.props = expanded;
    }
}

fn infer_module_for_effect(spec: &ProjectSpec, target: &str) -> Option<String> {
    // HTTP fetch target: e.g. "POST /api/newsletter" or "GET /api/healthz"
    if target.starts_with("GET ")
        || target.starts_with("POST ")
        || target.starts_with("PUT ")
        || target.starts_with("PATCH ")
        || target.starts_with("DELETE ")
        || target.starts_with("fetch ")
        || target.starts_with('/')
    {
        return Some("__fetch__".to_string());
    }

    // Member call target: e.g. "authClient.signIn.email" -> locate module exporting `authClient`
    let root_ident = target.split('.').next().unwrap_or(target);
    for comp in &spec.ui_components {
        if let Some(imp) = comp
            .extracted_ui
            .imported_modules
            .iter()
            .find(|m| m.local_name == root_ident)
        {
            return Some(imp.source.clone());
        }
    }
    None
}

fn is_http_method(name: &str) -> bool {
    matches!(name, "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS")
}

/// Detects Next.js App Router pages under `src/app/**/page.tsx` or `app/**/page.tsx`,
/// strips route groups `(auth)`, and collects dynamic parameters `[lang]`.
pub fn nextjs_page_route(rel_path: &str) -> Option<(String, Vec<String>)> {
    let trimmed = rel_path
        .strip_prefix("src/app/")
        .or_else(|| rel_path.strip_prefix("app/"))?;

    if trimmed == "page.tsx" || trimmed == "page.ts" {
        return Some(("/".to_string(), Vec::new()));
    }

    let dir = trimmed
        .strip_suffix("/page.tsx")
        .or_else(|| trimmed.strip_suffix("/page.ts"))?;

    let mut segments = Vec::new();
    let mut dynamic_params = Vec::new();

    for seg in dir.split('/') {
        if seg.is_empty() {
            continue;
        }
        // Private Next.js folders (`_components`) and Parallel Route slots (`@header`) are not standalone URL pages
        if seg.starts_with('_') || seg.starts_with('@') {
            return None;
        }
        // Route groups `(auth)`, `(studio)` are transparent in URLs
        if seg.starts_with('(') && seg.ends_with(')') {
            continue;
        }
        // Parallel route slots `@modal`
        if seg.starts_with('@') {
            continue;
        }
        if seg.starts_with('[') && seg.ends_with(']') {
            let param = seg
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim_start_matches("...");
            if !param.is_empty() {
                dynamic_params.push(param.to_string());
            }
        }
        segments.push(seg);
    }

    let route = if segments.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", segments.join("/"))
    };
    Some((route, dynamic_params))
}

/// Detects Next.js App Router API routes under `app/**/route.ts` or `src/app/**/route.ts`.
pub fn nextjs_api_route(rel_path: &str) -> Option<String> {
    let trimmed = rel_path
        .strip_prefix("src/app/")
        .or_else(|| rel_path.strip_prefix("app/"))?;

    let dir = trimmed
        .strip_suffix("/route.ts")
        .or_else(|| trimmed.strip_suffix("/route.tsx"))?;

    let mut segments = Vec::new();
    for seg in dir.split('/') {
        if seg.is_empty() || (seg.starts_with('(') && seg.ends_with(')')) {
            continue;
        }
        if seg.starts_with('_') {
            return None;
        }
        segments.push(seg);
    }

    Some(format!("/{}", segments.join("/")))
}

fn collect_dynamic_imports_from_var(
    var_decl: &VariableDeclaration<'_>,
    source: &str,
    dynamic_imports: &mut Vec<String>,
    imported_components: &mut Vec<String>,
) {
    for decl in &var_decl.declarations {
        let local_name = match &decl.id {
            BindingPattern::BindingIdentifier(bi) => Some(bi.name.to_string()),
            _ => None,
        };
        if let Some(init) = &decl.init {
            let txt = slice_text(source, init.span());
            if txt.contains("dynamic(") && txt.contains("import(") {
                if let Some(name) = local_name {
                    imported_components.push(name);
                }
                // Extract import("...") path
                if let Some(idx) = txt.find("import(") {
                    let after = &txt[idx + 7..];
                    let cleaned = after
                        .trim_start()
                        .trim_start_matches(&['"', '\''][..]);
                    if let Some(end) = cleaned.find(&['"', '\''][..]) {
                        dynamic_imports.push(cleaned[..end].to_string());
                    }
                }
            }
        }
    }
}

fn collect_string_outcomes_in_stmts(stmts: &[Statement<'_>], out: &mut BTreeSet<String>) {
    for stmt in stmts {
        match stmt {
            Statement::BlockStatement(b) => collect_string_outcomes_in_stmts(&b.body, out),
            Statement::IfStatement(ifs) => {
                extract_string_eq_expr(&ifs.test, out);
                collect_string_outcomes_in_stmts(std::slice::from_ref(&ifs.consequent), out);
                if let Some(alt) = &ifs.alternate {
                    collect_string_outcomes_in_stmts(std::slice::from_ref(alt), out);
                }
            }
            Statement::SwitchStatement(sw) => {
                for c in &sw.cases {
                    if let Some(Expression::StringLiteral(s)) = &c.test {
                        out.insert(s.value.display().to_string());
                    }
                    collect_string_outcomes_in_stmts(&c.consequent, out);
                }
            }
            _ => {}
        }
    }
}

fn extract_string_eq_expr(expr: &Expression<'_>, out: &mut BTreeSet<String>) {
    match expr {
        Expression::BinaryExpression(bin) => {
            if matches!(
                bin.operator,
                BinaryOperator::StrictEquality
                    | BinaryOperator::Equality
                    | BinaryOperator::StrictInequality
                    | BinaryOperator::Inequality
            ) {
                if let Expression::StringLiteral(s) = &bin.right {
                    out.insert(s.value.display().to_string());
                } else if let Expression::StringLiteral(s) = &bin.left {
                    out.insert(s.value.display().to_string());
                }
            }
        }
        Expression::LogicalExpression(l) => {
            extract_string_eq_expr(&l.left, out);
            extract_string_eq_expr(&l.right, out);
        }
        Expression::ParenthesizedExpression(p) => extract_string_eq_expr(&p.expression, out),
        _ => {}
    }
}

fn collect_api_route_facts(
    stmts: &[Statement<'_>],
    source: &str,
    statuses: &mut BTreeSet<u16>,
    error_codes: &mut BTreeSet<String>,
    json_keys: &mut BTreeSet<String>,
) {
    for stmt in stmts {
        match stmt {
            Statement::BlockStatement(b) => collect_api_route_facts(&b.body, source, statuses, error_codes, json_keys),
            Statement::ExpressionStatement(e) => collect_api_route_facts_expr(&e.expression, source, statuses, error_codes, json_keys),
            Statement::ReturnStatement(r) => {
                if let Some(arg) = &r.argument {
                    collect_api_route_facts_expr(arg, source, statuses, error_codes, json_keys);
                }
            }
            Statement::IfStatement(ifs) => {
                collect_api_route_facts(std::slice::from_ref(&ifs.consequent), source, statuses, error_codes, json_keys);
                if let Some(alt) = &ifs.alternate {
                    collect_api_route_facts(std::slice::from_ref(alt), source, statuses, error_codes, json_keys);
                }
            }
            Statement::TryStatement(tr) => {
                collect_api_route_facts(&tr.block.body, source, statuses, error_codes, json_keys);
                if let Some(h) = &tr.handler {
                    collect_api_route_facts(&h.body.body, source, statuses, error_codes, json_keys);
                }
                if let Some(fin) = &tr.finalizer {
                    collect_api_route_facts(&fin.body, source, statuses, error_codes, json_keys);
                }
            }
            Statement::SwitchStatement(sw) => {
                for c in &sw.cases {
                    collect_api_route_facts(&c.consequent, source, statuses, error_codes, json_keys);
                }
            }
            Statement::VariableDeclaration(v) => {
                for d in &v.declarations {
                    if let Some(init) = &d.init {
                        collect_api_route_facts_expr(init, source, statuses, error_codes, json_keys);
                    }
                }
            }
            _ => {}
        }
    }
}

fn collect_api_route_facts_expr(
    expr: &Expression<'_>,
    source: &str,
    statuses: &mut BTreeSet<u16>,
    error_codes: &mut BTreeSet<String>,
    json_keys: &mut BTreeSet<String>,
) {
    match expr {
        Expression::ObjectExpression(obj) => {
            for prop_kind in &obj.properties {
                if let ObjectPropertyKind::ObjectProperty(prop) = prop_kind {
                    let key = property_key_name(&prop.key, source);
                    if key == "status" {
                        if let Expression::NumericLiteral(n) = &prop.value {
                            let code = n.value as u16;
                            if (100..600).contains(&code) {
                                statuses.insert(code);
                            }
                        } else if let Expression::ConditionalExpression(c) = &prop.value {
                            if let Expression::NumericLiteral(n) = &c.consequent {
                                statuses.insert(n.value as u16);
                            }
                            if let Expression::NumericLiteral(n) = &c.alternate {
                                statuses.insert(n.value as u16);
                            }
                        }
                    } else if key == "code" {
                        if let Expression::StringLiteral(s) = &prop.value {
                            error_codes.insert(s.value.display().to_string());
                        }
                    }
                    collect_api_route_facts_expr(&prop.value, source, statuses, error_codes, json_keys);
                }
            }
        }
        Expression::CallExpression(call) => {
            let callee_txt = slice_text(source, call.callee.span());
            if callee_txt.contains("Response.json") || callee_txt.contains("NextResponse.json") {
                if call.arguments.len() == 1 {
                    statuses.insert(200);
                }
                if let Some(first_expr) = call.arguments.first().and_then(|a| a.as_expression()) {
                    if let Expression::ObjectExpression(obj) = first_expr {
                        for prop_kind in &obj.properties {
                            if let ObjectPropertyKind::ObjectProperty(prop) = prop_kind {
                                let k = property_key_name(&prop.key, source);
                                if !k.is_empty() {
                                    json_keys.insert(k);
                                }
                            }
                        }
                    }
                }
            }
            for arg in &call.arguments {
                if let Some(e) = arg.as_expression() {
                    collect_api_route_facts_expr(e, source, statuses, error_codes, json_keys);
                }
            }
        }
        Expression::NewExpression(ne) => {
            let callee_txt = slice_text(source, ne.callee.span());
            if (callee_txt.contains("Response")) && ne.arguments.len() <= 1 {
                statuses.insert(200);
            }
            for arg in &ne.arguments {
                if let Some(e) = arg.as_expression() {
                    collect_api_route_facts_expr(e, source, statuses, error_codes, json_keys);
                }
            }
        }
        Expression::ArrowFunctionExpression(af) => {
            if let Some(b) = af.body.as_function_body() {
                collect_api_route_facts(&b.statements, source, statuses, error_codes, json_keys);
            } else if let Some(e) = af.body.as_expression() {
                collect_api_route_facts_expr(e, source, statuses, error_codes, json_keys);
            }
        }
        Expression::FunctionExpression(fe) => {
            if let Some(b) = &fe.body {
                collect_api_route_facts(&b.statements, source, statuses, error_codes, json_keys);
            }
        }
        Expression::AwaitExpression(a) => collect_api_route_facts_expr(&a.argument, source, statuses, error_codes, json_keys),
        Expression::ParenthesizedExpression(p) => collect_api_route_facts_expr(&p.expression, source, statuses, error_codes, json_keys),
        Expression::ConditionalExpression(c) => {
            collect_api_route_facts_expr(&c.consequent, source, statuses, error_codes, json_keys);
            collect_api_route_facts_expr(&c.alternate, source, statuses, error_codes, json_keys);
        }
        _ => {}
    }
}

fn find_leading_jsdoc(source: &str, comments: &[Comment], target_start: usize) -> Option<(String, usize)> {
    find_leading_jsdoc_with_offset(source, comments, target_start).map(|(r, l, _)| (r, l))
}

fn find_leading_jsdoc_with_offset(
    source: &str,
    comments: &[Comment],
    target_start: usize,
) -> Option<(String, usize, usize)> {
    let mut best: Option<&Comment> = None;
    for c in comments {
        let end = c.span.end as usize;
        if end <= target_start {
            let between = &source[end..target_start];
            if between.trim().is_empty() && c.is_block() {
                let raw = &source[c.span.start as usize..end];
                if raw.starts_with("/**") {
                    best = Some(c);
                }
            }
        }
    }
    best.map(|c| {
        let start = c.span.start as usize;
        let raw = source[start..c.span.end as usize].to_string();
        let (line, _) = line_col(source, start);
        (raw, line, start)
    })
}

fn line_col(source: &str, byte_offset: usize) -> (usize, usize) {
    let safe_offset = byte_offset.min(source.len());
    let prefix = &source[..safe_offset];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let col = match prefix.rfind('\n') {
        Some(idx) => prefix[idx + 1..].chars().count() + 1,
        None => prefix.chars().count() + 1,
    };
    (line, col)
}

fn extract_type_alias(rel_path: &str, source: &str, decl: &TSTypeAliasDeclaration<'_>, spec: &mut ProjectSpec) {
    let name = decl.id.name.to_string();
    let (line, col) = line_col(source, decl.span.start as usize);
    let loc = SourceLocation {
        file: rel_path.to_string(),
        line,
        col,
    };

    let kind = match &decl.type_annotation {
        TSType::TSUnionType(u) => parse_union_type(source, u),
        TSType::TSTypeLiteral(lit) => TypeKind::Interface {
            fields: extract_type_literal_fields(source, lit),
        },
        other => TypeKind::Alias {
            target: slice_text(source, other.span()).trim().to_string(),
        },
    };

    spec.types.insert(
        name.clone(),
        TypeDef {
            name,
            kind,
            location: Some(loc),
        },
    );
}

fn extract_type_literal_fields(source: &str, lit: &TSTypeLiteral<'_>) -> Vec<FieldDef> {
    let mut fields = Vec::new();
    for sig in &lit.members {
        if let TSSignature::TSPropertySignature(prop) = sig {
            let pname = property_key_name(&prop.key, source);
            let ty = prop
                .type_annotation
                .as_ref()
                .map(|a| slice_text(source, a.type_annotation.span()).trim().to_string())
                .unwrap_or_else(|| "unknown".to_string());
            fields.push(FieldDef {
                name: pname,
                ty,
                optional: prop.optional,
            });
        }
    }
    fields
}

fn parse_union_type(source: &str, union: &TSUnionType<'_>) -> TypeKind {
    let mut string_vals = Vec::new();
    let mut all_strings = true;
    for t in &union.types {
        if let TSType::TSLiteralType(lit) = t {
            if let TSLiteral::StringLiteral(s) = &lit.literal {
                string_vals.push(s.value.display().to_string());
                continue;
            }
        }
        all_strings = false;
        break;
    }
    if all_strings && !string_vals.is_empty() {
        return TypeKind::StringUnion { values: string_vals };
    }

    let mut discriminant_name: Option<String> = None;
    let mut variants = Vec::new();
    let mut all_discriminated = true;

    for t in &union.types {
        if let TSType::TSTypeLiteral(lit) = t {
            let mut found_tag: Option<(String, String)> = None;
            let mut other_fields = Vec::new();
            for sig in &lit.members {
                if let TSSignature::TSPropertySignature(prop) = sig {
                    let pname = property_key_name(&prop.key, source);
                    if let Some(ann) = &prop.type_annotation {
                        if let TSType::TSLiteralType(tl) = &ann.type_annotation {
                            if let TSLiteral::StringLiteral(s) = &tl.literal {
                                if found_tag.is_none()
                                    && (pname == "kind"
                                        || pname == "type"
                                        || pname == "status"
                                        || pname == "tag"
                                        || pname.ends_with("Kind")
                                        || pname.ends_with("Type"))
                                {
                                    found_tag = Some((pname, s.value.display().to_string()));
                                    continue;
                                }
                            }
                        }
                        other_fields.push(FieldDef {
                            name: pname,
                            ty: slice_text(source, ann.type_annotation.span()).trim().to_string(),
                            optional: prop.optional,
                        });
                    }
                }
            }
            if let Some((disc, vname)) = found_tag {
                if let Some(existing) = &discriminant_name {
                    if existing != &disc {
                        all_discriminated = false;
                        break;
                    }
                } else {
                    discriminant_name = Some(disc);
                }
                variants.push(UnionVariant {
                    name: vname,
                    fields: other_fields,
                });
            } else {
                all_discriminated = false;
                break;
            }
        } else {
            all_discriminated = false;
            break;
        }
    }

    if all_discriminated && !variants.is_empty() {
        TypeKind::DiscriminatedUnion {
            discriminant: discriminant_name.unwrap_or_else(|| "kind".to_string()),
            variants,
        }
    } else {
        TypeKind::Alias {
            target: slice_text(source, union.span).trim().to_string(),
        }
    }
}

fn extract_interface(
    rel_path: &str,
    source: &str,
    decl: &TSInterfaceDeclaration<'_>,
    leading_jsdoc: Option<&(String, usize)>,
    spec: &mut ProjectSpec,
) {
    let name = decl.id.name.to_string();
    let (line, col) = line_col(source, decl.span.start as usize);
    let loc = SourceLocation {
        file: rel_path.to_string(),
        line,
        col,
    };

    let mut fields = Vec::new();
    for sig in &decl.body.body {
        if let TSSignature::TSPropertySignature(prop) = sig {
            let pname = property_key_name(&prop.key, source);
            let ty = prop
                .type_annotation
                .as_ref()
                .map(|a| slice_text(source, a.type_annotation.span()).trim().to_string())
                .unwrap_or_else(|| "unknown".to_string());
            fields.push(FieldDef {
                name: pname,
                ty,
                optional: prop.optional,
            });
        }
    }

    spec.types.insert(
        name.clone(),
        TypeDef {
            name: name.clone(),
            kind: TypeKind::Interface { fields: fields.clone() },
            location: Some(loc.clone()),
        },
    );

    if let Some((raw, jline)) = leading_jsdoc {
        let jsdoc = parse_jsdoc(raw, rel_path, *jline);
        if jsdoc.state_name.is_some() || !jsdoc.invariants.is_empty() {
            spec.states.push(StateContract {
                name: jsdoc.state_name.unwrap_or(name),
                doc: jsdoc.doc,
                fields,
                invariants: jsdoc.invariants,
                location: loc,
            });
        }
    }
}

fn extract_props_from_params(params: &FormalParameters<'_>, source: &str) -> Vec<FieldDef> {
    let Some(first) = params.items.first() else {
        return Vec::new();
    };
    let Some(ann) = &first.type_annotation else {
        return Vec::new();
    };
    match &ann.type_annotation {
        TSType::TSTypeLiteral(lit) => extract_type_literal_fields(source, lit),
        TSType::TSTypeReference(tr) => {
            let type_name = slice_text(source, tr.type_name.span()).trim().to_string();
            vec![FieldDef {
                name: format!("__props_ref__:{type_name}"),
                ty: type_name,
                optional: false,
            }]
        }
        _ => Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn extract_var_components_or_functions(
    rel_path: &str,
    source: &str,
    var_decl: &VariableDeclaration<'_>,
    is_client: bool,
    is_server_file: bool,
    is_exported: bool,
    leading_jsdoc: Option<&(String, usize)>,
    imported_modules: &[ImportedSymbol],
    spec: &mut ProjectSpec,
) {
    for decl in &var_decl.declarations {
        let BindingPattern::BindingIdentifier(bi) = &decl.id else {
            continue;
        };
        let Some(init) = &decl.init else { continue };
        let name = bi.name.to_string();
        let (line, col) = line_col(source, decl.span.start as usize);
        let loc = SourceLocation {
            file: rel_path.to_string(),
            line,
            col,
        };

        let (is_async, params, return_type_opt, body_stmts, body_expr, body_is_stub, is_server_action) = match init {
            Expression::ArrowFunctionExpression(af) => {
                let (stmts, expr, is_stub, srv) = if let Some(b) = af.body.as_function_body() {
                    (
                        Some(b.statements.as_slice()),
                        None,
                        is_stub_body(b, source),
                        is_server_file || b.directives.iter().any(|d| d.directive.as_str() == "use server"),
                    )
                } else {
                    (None, af.body.as_expression(), false, is_server_file)
                };
                let rt = af.return_type.as_ref().map(|r| {
                    unwrap_promise_type(slice_text(source, r.type_annotation.span()).trim())
                });
                (af.r#async, &af.params, rt, stmts, expr, is_stub, srv)
            }
            Expression::FunctionExpression(fe) => {
                let Some(b) = &fe.body else { continue };
                let is_stub = is_stub_body(b, source);
                let srv = is_server_file || b.directives.iter().any(|d| d.directive.as_str() == "use server");
                let rt = fe.return_type.as_ref().map(|r| {
                    unwrap_promise_type(slice_text(source, r.type_annotation.span()).trim())
                });
                (fe.r#async, &fe.params, rt, Some(b.statements.as_slice()), None, is_stub, srv)
            }
            _ => continue,
        };

        extract_body_and_register(
            rel_path,
            source,
            name,
            loc,
            is_client,
            is_server_action,
            false,
            is_exported,
            is_async,
            body_is_stub,
            params,
            return_type_opt,
            body_stmts,
            body_expr,
            leading_jsdoc,
            imported_modules,
            spec,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn extract_function_or_component(
    rel_path: &str,
    source: &str,
    func: &Function<'_>,
    is_client: bool,
    is_server_file: bool,
    is_default_export: bool,
    is_exported: bool,
    leading_jsdoc: Option<&(String, usize)>,
    imported_modules: &[ImportedSymbol],
    spec: &mut ProjectSpec,
) {
    let Some(id) = &func.id else { return };
    let name = id.name.to_string();
    let (line, col) = line_col(source, func.span.start as usize);
    let loc = SourceLocation {
        file: rel_path.to_string(),
        line,
        col,
    };

    let is_stub = func
        .body
        .as_ref()
        .map(|b| is_stub_body(b, source))
        .unwrap_or(true);
    let is_server_action = is_server_file
        || func
            .body
            .as_ref()
            .map(|b| b.directives.iter().any(|d| d.directive.as_str() == "use server"))
            .unwrap_or(false);

    let return_type = func.return_type.as_ref().map(|rt| {
        let raw = slice_text(source, rt.type_annotation.span()).trim().to_string();
        unwrap_promise_type(&raw)
    });

    extract_body_and_register(
        rel_path,
        source,
        name,
        loc,
        is_client,
        is_server_action,
        is_default_export,
        is_exported,
        func.r#async,
        is_stub,
        &func.params,
        return_type,
        func.body.as_ref().map(|b| b.statements.as_slice()),
        None,
        leading_jsdoc,
        imported_modules,
        spec,
    );
}

#[allow(clippy::too_many_arguments)]
fn extract_body_and_register(
    rel_path: &str,
    source: &str,
    name: String,
    loc: SourceLocation,
    is_client: bool,
    is_server_action: bool,
    is_default_export: bool,
    is_exported: bool,
    is_async: bool,
    is_stub: bool,
    formal_params: &FormalParameters<'_>,
    return_type: Option<String>,
    body_stmts: Option<&[Statement<'_>]>,
    body_expr: Option<&Expression<'_>>,
    leading_jsdoc: Option<&(String, usize)>,
    imported_modules: &[ImportedSymbol],
    spec: &mut ProjectSpec,
) {
    let parsed_doc = leading_jsdoc
        .map(|(raw, jline)| parse_jsdoc(raw, rel_path, *jline))
        .unwrap_or_default();

    let mut ui_map = ExtractedUiMap::default();
    let mut contains_jsx = false;
    if body_stmts.is_some() || body_expr.is_some() {
        let mut collector = UiBodyCollector {
            source,
            map: &mut ui_map,
            contains_jsx: &mut contains_jsx,
            called_set: BTreeSet::new(),
            handled_set: BTreeSet::new(),
            router_set: BTreeSet::new(),
            slot_set: BTreeSet::new(),
            fetch_set: BTreeSet::new(),
            member_set: BTreeSet::new(),
        };
        if let Some(stmts) = body_stmts {
            collector.visit_statements(stmts);
        }
        if let Some(expr) = body_expr {
            collector.visit_expr(expr);
        }
        let UiBodyCollector {
            called_set,
            handled_set,
            router_set,
            slot_set,
            fetch_set,
            member_set,
            ..
        } = collector;
        ui_map.called_functions = called_set.into_iter().collect();
        ui_map.handled_outcomes = handled_set.into_iter().collect();
        ui_map.router_targets = router_set.into_iter().collect();
        ui_map.alert_slots = slot_set.into_iter().collect();
        ui_map.fetch_calls = fetch_set.into_iter().collect();
        ui_map.member_calls = member_set.into_iter().collect();
        ui_map.imported_modules = imported_modules.to_vec();
    }

    // Register any `@case` pure business-logic contracts attached to this function
    for lc in &parsed_doc.logic_cases {
        spec.logic_cases.push(yanluo_ir::LogicCaseSpec {
            function_name: name.clone(),
            module_path: rel_path.to_string(),
            case_name: lc.case_name.clone(),
            args_json: lc.args_json.clone(),
            expected_json: lc.expected_json.clone(),
            expected_throws: lc.expected_throws.clone(),
            location: lc.location.clone(),
        });
    }

    let is_ui_component = !parsed_doc.ui_actions.is_empty()
        || (contains_jsx
            && name
                .chars()
                .next()
                .map(|c| c.is_uppercase())
                .unwrap_or(false));

    if is_ui_component {
        let props = extract_props_from_params(formal_params, source);
        spec.ui_components.push(UiComponentSpec {
            name,
            doc: parsed_doc.doc,
            module_path: rel_path.to_string(),
            is_client,
            is_stub,
            is_default_export,
            is_exported,
            props,
            actions: parsed_doc.ui_actions,
            extracted_ui: ui_map,
            location: loc,
        });
        return;
    }

    if parsed_doc.returns.is_some()
        || !parsed_doc.throws.is_empty()
        || !parsed_doc.assumes.is_empty()
        || parsed_doc.effect_target.is_some()
    {
        let mut params = Vec::new();
        for p in &formal_params.items {
            let pname = match &p.pattern {
                BindingPattern::BindingIdentifier(bi) => bi.name.to_string(),
                _ => slice_text(source, p.pattern.span()).trim().to_string(),
            };
            let ts_type = p
                .type_annotation
                .as_ref()
                .map(|a| slice_text(source, a.type_annotation.span()).trim().to_string())
                .unwrap_or_else(|| "unknown".to_string());
            let constraint = parsed_doc
                .param_constraints
                .iter()
                .find(|(k, _)| k == &pname)
                .map(|(_, v)| v.clone());
            params.push(ParamSpec {
                name: pname,
                ts_type,
                constraint,
            });
        }

        for (k, v) in &parsed_doc.param_constraints {
            if !params.iter().any(|p| &p.name == k) {
                params.push(ParamSpec {
                    name: format!("__unknown__:{k}"),
                    ts_type: "missing".to_string(),
                    constraint: Some(v.clone()),
                });
            }
        }

        let (final_name, final_module_path) = if let Some(eff_t) = &parsed_doc.effect_target {
            let is_fetch = eff_t.starts_with("GET ")
                || eff_t.starts_with("POST ")
                || eff_t.starts_with("PUT ")
                || eff_t.starts_with("PATCH ")
                || eff_t.starts_with("DELETE ")
                || eff_t.starts_with('/');
            (
                eff_t.clone(),
                if is_fetch {
                    "__fetch__".to_string()
                } else {
                    rel_path.to_string()
                },
            )
        } else {
            (name, rel_path.to_string())
        };

        spec.functions.push(FunctionContract {
            name: final_name,
            doc: parsed_doc.doc,
            module_path: final_module_path,
            is_async,
            is_stub,
            is_server_action,
            is_default_export,
            member_target: parsed_doc.effect_target,
            params,
            return_type,
            throws: parsed_doc.throws,
            returns: parsed_doc.returns,
            assumes: parsed_doc.assumes,
            location: loc,
        });
    }
}

fn unwrap_promise_type(raw: &str) -> String {
    let s = raw.trim();
    if let Some(inner) = s.strip_prefix("Promise<").and_then(|r| r.strip_suffix('>')) {
        inner.trim().to_string()
    } else {
        s.to_string()
    }
}

fn is_stub_body(body: &FunctionBody<'_>, source: &str) -> bool {
    if body.statements.is_empty() {
        return true;
    }
    if body.statements.len() == 1 {
        if let Statement::ThrowStatement(ts) = &body.statements[0] {
            let txt = slice_text(source, ts.span);
            if txt.contains("TODO") || txt.contains("NOT_IMPLEMENTED") {
                return true;
            }
        }
    }
    false
}

fn property_key_name(key: &PropertyKey<'_>, source: &str) -> String {
    match key {
        PropertyKey::StaticIdentifier(id) => id.name.to_string(),
        PropertyKey::StringLiteral(s) => s.value.display().to_string(),
        other => slice_text(source, other.span()).trim().to_string(),
    }
}

fn slice_text<'a>(source: &'a str, span: oxc_span::Span) -> &'a str {
    let start = (span.start as usize).min(source.len());
    let end = (span.end as usize).min(source.len());
    &source[start..end]
}

struct UiBodyCollector<'a> {
    source: &'a str,
    map: &'a mut ExtractedUiMap,
    contains_jsx: &'a mut bool,
    called_set: BTreeSet<String>,
    handled_set: BTreeSet<String>,
    router_set: BTreeSet<String>,
    slot_set: BTreeSet<String>,
    fetch_set: BTreeSet<DetectedFetchCall>,
    member_set: BTreeSet<String>,
}

impl<'a> UiBodyCollector<'a> {
    fn visit_statements(&mut self, stmts: &[Statement<'_>]) {
        for stmt in stmts {
            self.visit_statement(stmt);
        }
    }

    fn visit_statement(&mut self, stmt: &Statement<'_>) {
        match stmt {
            Statement::BlockStatement(b) => self.visit_statements(&b.body),
            Statement::ExpressionStatement(e) => self.visit_expr(&e.expression),
            Statement::ReturnStatement(r) => {
                if let Some(arg) = &r.argument {
                    self.visit_expr(arg);
                }
            }
            Statement::VariableDeclaration(v) => {
                for decl in &v.declarations {
                    if let Some(init) = &decl.init {
                        self.visit_expr(init);
                    }
                }
            }
            Statement::FunctionDeclaration(f) => {
                if let Some(b) = &f.body {
                    self.visit_statements(&b.statements);
                }
            }
            Statement::IfStatement(ifs) => {
                self.visit_expr(&ifs.test);
                self.extract_outcome_comparison(&ifs.test);
                self.visit_statement(&ifs.consequent);
                if let Some(alt) = &ifs.alternate {
                    self.visit_statement(alt);
                }
            }
            Statement::SwitchStatement(sw) => {
                self.visit_expr(&sw.discriminant);
                for case in &sw.cases {
                    if let Some(test) = &case.test {
                        if let Expression::StringLiteral(s) = test {
                            self.handled_set.insert(s.value.display().to_string());
                        }
                        self.visit_expr(test);
                    }
                    self.visit_statements(&case.consequent);
                }
            }
            Statement::TryStatement(tr) => {
                self.map.has_try_catch = true;
                self.visit_statements(&tr.block.body);
                if let Some(h) = &tr.handler {
                    self.handled_set.insert("network_error".to_string());
                    self.handled_set.insert("error".to_string());
                    self.visit_statements(&h.body.body);
                }
                if let Some(fin) = &tr.finalizer {
                    self.map.has_finally_reset = true;
                    self.visit_statements(&fin.body);
                }
            }
            _ => {}
        }
    }

    fn extract_outcome_comparison(&mut self, expr: &Expression<'_>) {
        match expr {
            Expression::BinaryExpression(bin) => {
                if matches!(
                    bin.operator,
                    BinaryOperator::StrictEquality
                        | BinaryOperator::Equality
                        | BinaryOperator::StrictInequality
                        | BinaryOperator::Inequality
                ) {
                    if let Expression::StringLiteral(s) = &bin.right {
                        self.handled_set.insert(s.value.display().to_string());
                    } else if let Expression::StringLiteral(s) = &bin.left {
                        self.handled_set.insert(s.value.display().to_string());
                    }
                } else if matches!(bin.operator, BinaryOperator::In) {
                    if let Expression::StringLiteral(s) = &bin.left {
                        self.handled_set.insert(s.value.display().to_string());
                    }
                    self.handled_set.insert("ok".to_string());
                }
            }
            Expression::LogicalExpression(l) => {
                let txt = slice_text(self.source, expr.span());
                if txt.contains(".data") && txt.contains(".error") {
                    self.handled_set.insert("ok".to_string());
                    self.handled_set.insert("error".to_string());
                }
                self.extract_outcome_comparison(&l.left);
                self.extract_outcome_comparison(&l.right);
            }
            Expression::ParenthesizedExpression(p) => self.extract_outcome_comparison(&p.expression),
            _ => {}
        }
    }

    fn visit_expr(&mut self, expr: &Expression<'_>) {
        match expr {
            Expression::ParenthesizedExpression(p) => self.visit_expr(&p.expression),
            Expression::AwaitExpression(a) => self.visit_expr(&a.argument),
            Expression::UnaryExpression(u) => self.visit_expr(&u.argument),
            Expression::ChainExpression(c) => {
                match &c.expression {
                    ChainElement::CallExpression(call) => {
                        self.inspect_call(call);
                        self.visit_expr(&call.callee);
                        for arg in &call.arguments {
                            if let Some(e) = arg.as_expression() {
                                self.visit_expr(e);
                            }
                        }
                    }
                    ChainElement::StaticMemberExpression(m) => self.visit_expr(&m.object),
                    ChainElement::ComputedMemberExpression(m) => {
                        self.visit_expr(&m.object);
                        self.visit_expr(&m.expression);
                    }
                    _ => {}
                }
            }
            Expression::StaticMemberExpression(m) => self.visit_expr(&m.object),
            Expression::ComputedMemberExpression(m) => {
                self.visit_expr(&m.object);
                self.visit_expr(&m.expression);
            }
            Expression::ObjectExpression(obj) => {
                for prop_kind in &obj.properties {
                    match prop_kind {
                        ObjectPropertyKind::ObjectProperty(prop) => self.visit_expr(&prop.value),
                        ObjectPropertyKind::MethodProperty(m) => {
                            if let Some(b) = &m.value.body {
                                self.visit_statements(&b.statements);
                            }
                        }
                        ObjectPropertyKind::SpreadProperty(sp) => self.visit_expr(&sp.argument),
                    }
                }
            }
            Expression::ArrayExpression(arr) => {
                for elem in &arr.elements {
                    match elem {
                        ArrayExpressionElement::SpreadElement(sp) => self.visit_expr(&sp.argument),
                        other => {
                            if let Some(e) = other.as_expression() {
                                self.visit_expr(e);
                            }
                        }
                    }
                }
            }
            Expression::TSAsExpression(t) => self.visit_expr(&t.expression),
            Expression::TSSatisfiesExpression(t) => self.visit_expr(&t.expression),
            Expression::TSNonNullExpression(t) => self.visit_expr(&t.expression),
            Expression::BinaryExpression(b) => {
                self.visit_expr(&b.left);
                self.visit_expr(&b.right);
            }
            Expression::LogicalExpression(l) => {
                self.visit_expr(&l.left);
                self.visit_expr(&l.right);
            }
            Expression::ConditionalExpression(c) => {
                self.visit_expr(&c.test);
                self.visit_expr(&c.consequent);
                self.visit_expr(&c.alternate);
            }
            Expression::AssignmentExpression(a) => self.visit_expr(&a.right),
            Expression::ArrowFunctionExpression(af) => {
                if let Some(b) = af.body.as_function_body() {
                    self.visit_statements(&b.statements);
                } else if let Some(e) = af.body.as_expression() {
                    self.visit_expr(e);
                }
            }
            Expression::FunctionExpression(fe) => {
                if let Some(b) = &fe.body {
                    self.visit_statements(&b.statements);
                }
            }
            Expression::CallExpression(call) => {
                self.inspect_call(call);
                self.visit_expr(&call.callee);
                for arg in &call.arguments {
                    if let Some(e) = arg.as_expression() {
                        self.visit_expr(e);
                    }
                }
            }
            Expression::JSXElement(el) => {
                *self.contains_jsx = true;
                self.inspect_jsx_element(el);
            }
            Expression::JSXFragment(fr) => {
                *self.contains_jsx = true;
                for ch in &fr.children {
                    self.visit_jsx_child(ch);
                }
            }
            _ => {}
        }
    }

    fn inspect_call(&mut self, call: &CallExpression<'_>) {
        match &call.callee {
            Expression::Identifier(id) => {
                let name = id.name.as_str();
                if name == "useRouter" {
                    self.map.uses_router = true;
                } else if name == "redirect" {
                    self.map.uses_router = true;
                    if let Some(first) = call.arguments.first().and_then(|a| a.as_expression()) {
                        if let Some(route) = extract_route_prefix(first) {
                            self.router_set.insert(route);
                        }
                    }
                } else if name == "fetch" {
                    if let Some((url, method)) = extract_fetch_call(call, self.source) {
                        self.called_set.insert(format!("{method} {url}"));
                        self.fetch_set.insert(DetectedFetchCall { url, method });
                    }
                }
                self.called_set.insert(name.to_string());
            }
            Expression::StaticMemberExpression(mem) => {
                let prop = mem.property.name.as_str();
                let chain = extract_member_chain(mem, self.source);
                let obj = slice_text(self.source, mem.object.span());
                if (obj.contains("router") || obj.contains("Router")) && (prop == "push" || prop == "replace") {
                    self.map.uses_router = true;
                    if let Some(first) = call.arguments.first().and_then(|a| a.as_expression()) {
                        if let Some(route) = extract_route_prefix(first) {
                            self.router_set.insert(route);
                        }
                    }
                }
                if prop == "catch" {
                    self.handled_set.insert("network_error".to_string());
                    self.handled_set.insert("failed".to_string());
                    self.handled_set.insert("error".to_string());
                }
                if let Some(full) = chain {
                    self.member_set.insert(full.clone());
                    self.called_set.insert(full);
                } else {
                    self.called_set.insert(format!("{obj}.{prop}"));
                }
            }
            _ => {}
        }
    }

    fn inspect_jsx_element(&mut self, el: &JSXElement<'_>) {
        let tag_name = jsx_element_name(&el.opening_element.name, self.source);
        let mut attr_name: Option<String> = None;
        let mut attr_type: Option<String> = None;
        let mut attr_required = false;
        let mut attr_min_len: Option<usize> = None;
        let mut attr_role: Option<String> = None;
        let mut attr_slot: Option<String> = None;
        let mut on_submit: Option<String> = None;
        let mut form_action: Option<String> = None;
        let mut on_click: Option<String> = None;

        for attr_item in &el.opening_element.attributes {
            if let JSXAttributeItem::Attribute(attr) = attr_item {
                let key = match &attr.name {
                    JSXAttributeName::Identifier(id) => id.name.as_str(),
                    _ => continue,
                };
                match key {
                    "name" => attr_name = jsx_attr_string(&attr.value),
                    "type" => attr_type = jsx_attr_string(&attr.value),
                    "required" => attr_required = true,
                    "minLength" => attr_min_len = jsx_attr_usize(&attr.value),
                    "role" => attr_role = jsx_attr_string(&attr.value),
                    "data-slot" | "data-ve" => attr_slot = jsx_attr_string(&attr.value),
                    "onSubmit" => {
                        on_submit = jsx_attr_handler_name(&attr.value, self.source);
                        if let Some(JSXAttributeValue::ExpressionContainer(c)) = &attr.value {
                            if let Some(e) = c.expression.as_expression() {
                                self.visit_expr(e);
                            }
                        }
                    }
                    "action" => {
                        form_action = jsx_attr_handler_name(&attr.value, self.source);
                        if let Some(ref handler) = form_action {
                            if !handler.starts_with('/') && !handler.contains(' ') {
                                self.called_set.insert(handler.clone());
                            }
                        }
                        if let Some(JSXAttributeValue::ExpressionContainer(c)) = &attr.value {
                            if let Some(e) = c.expression.as_expression() {
                                self.visit_expr(e);
                            }
                        }
                    }
                    "onClick" => {
                        on_click = jsx_attr_handler_name(&attr.value, self.source);
                        if let Some(JSXAttributeValue::ExpressionContainer(c)) = &attr.value {
                            if let Some(e) = c.expression.as_expression() {
                                self.visit_expr(e);
                            }
                        }
                    }
                    _ => {
                        if let Some(JSXAttributeValue::ExpressionContainer(c)) = &attr.value {
                            if let Some(e) = c.expression.as_expression() {
                                self.visit_expr(e);
                            }
                        }
                    }
                }
            }
        }

        // Standard HTML inputs + Shadcn <Input> + react-hook-form <FormField name="...">
        if tag_name == "input" || tag_name == "Input" || tag_name == "textarea" || tag_name == "Textarea" {
            if let Some(name) = attr_name {
                self.push_or_update_input(UiInputField {
                    name,
                    input_type: attr_type.clone().unwrap_or_else(|| "text".to_string()),
                    required: attr_required,
                    min_length: attr_min_len,
                });
            }
        } else if tag_name == "FormField" || tag_name == "Controller" {
            if let Some(name) = attr_name {
                let inferred_type = if name.to_lowercase().contains("email") {
                    "email"
                } else if name.to_lowercase().contains("pass") {
                    "password"
                } else {
                    "text"
                };
                self.push_or_update_input(UiInputField {
                    name,
                    input_type: inferred_type.to_string(),
                    required: attr_required,
                    min_length: attr_min_len,
                });
            }
        }

        if tag_name == "form" {
            if let Some(handler) = on_submit {
                self.map.triggers.push(UiTriggerElement {
                    element: "form".into(),
                    event: "onSubmit".into(),
                    handler: Some(handler),
                    button_type: Some("submit".into()),
                });
            } else if let Some(handler) = form_action {
                self.map.triggers.push(UiTriggerElement {
                    element: "form".into(),
                    event: "action".into(),
                    handler: Some(handler),
                    button_type: Some("submit".into()),
                });
            }
        }

        if tag_name == "button" || tag_name == "Button" {
            if attr_type.as_deref() == Some("submit") || on_click.is_some() {
                self.map.triggers.push(UiTriggerElement {
                    element: tag_name.clone(),
                    event: if on_click.is_some() {
                        "onClick".into()
                    } else {
                        "submit".into()
                    },
                    handler: on_click,
                    button_type: attr_type,
                });
            }
        }

        // Recognize `role="alert"` as well as Shadcn/Radix `<Alert>` components
        if attr_role.as_deref() == Some("alert") || tag_name == "Alert" {
            self.slot_set.insert("error".to_string());
        }
        if let Some(slot) = attr_slot {
            self.slot_set.insert(slot);
        }

        for ch in &el.children {
            self.visit_jsx_child(ch);
        }
    }

    fn push_or_update_input(&mut self, field: UiInputField) {
        if let Some(existing) = self.map.inputs.iter_mut().find(|i| i.name == field.name) {
            if existing.input_type == "text" && field.input_type != "text" {
                existing.input_type = field.input_type;
            }
            existing.required |= field.required;
            if existing.min_length.is_none() {
                existing.min_length = field.min_length;
            }
        } else {
            self.map.inputs.push(field);
        }
    }

    fn visit_jsx_child(&mut self, child: &JSXChild<'_>) {
        match child {
            JSXChild::Element(el) => self.inspect_jsx_element(el),
            JSXChild::Fragment(fr) => {
                for c in &fr.children {
                    self.visit_jsx_child(c);
                }
            }
            JSXChild::ExpressionContainer(ec) => {
                if let Some(e) = ec.expression.as_expression() {
                    self.visit_expr(e);
                }
            }
            _ => {}
        }
    }
}

fn extract_member_chain(mem: &StaticMemberExpression<'_>, source: &str) -> Option<String> {
    let mut parts = vec![mem.property.name.to_string()];
    let mut cur = &mem.object;
    loop {
        match cur {
            Expression::StaticMemberExpression(inner) => {
                parts.push(inner.property.name.to_string());
                cur = &inner.object;
            }
            Expression::Identifier(id) => {
                parts.push(id.name.to_string());
                break;
            }
            _ => {
                let raw = slice_text(source, cur.span()).trim();
                if raw.len() <= 32 && !raw.contains('(') && !raw.contains(' ') {
                    parts.push(raw.to_string());
                    break;
                }
                return None;
            }
        }
    }
    parts.reverse();
    Some(parts.join("."))
}

fn extract_fetch_call(call: &CallExpression<'_>, source: &str) -> Option<(String, String)> {
    let url_expr = call.arguments.first()?.as_expression()?;
    let url = extract_route_prefix(url_expr)?;
    let mut method = "GET".to_string();
    if let Some(opts_expr) = call.arguments.get(1).and_then(|a| a.as_expression()) {
        if let Expression::ObjectExpression(obj) = opts_expr {
            for prop_kind in &obj.properties {
                if let ObjectPropertyKind::ObjectProperty(prop) = prop_kind {
                    if property_key_name(&prop.key, source) == "method" {
                        if let Expression::StringLiteral(s) = &prop.value {
                            method = s.value.display().to_string().to_uppercase();
                        }
                    }
                }
            }
        }
    }
    Some((url, method))
}

fn extract_route_prefix(expr: &Expression<'_>) -> Option<String> {
    match expr {
        Expression::StringLiteral(s) => Some(strip_query(&s.value.display().to_string())),
        Expression::TemplateLiteral(tl) => tl
            .quasis
            .first()
            .map(|q| strip_query(q.value.raw.as_str())),
        _ => None,
    }
}

fn strip_query(route: &str) -> String {
    route.split('?').next().unwrap_or(route).to_string()
}

fn jsx_element_name(name: &JSXElementName<'_>, source: &str) -> String {
    match name {
        JSXElementName::Identifier(id) => id.name.to_string(),
        JSXElementName::IdentifierReference(id) => id.name.to_string(),
        other => slice_text(source, other.span()).to_string(),
    }
}

fn jsx_attr_string(val: &Option<JSXAttributeValue<'_>>) -> Option<String> {
    match val {
        Some(JSXAttributeValue::StringLiteral(s)) => Some(s.value.display().to_string()),
        Some(JSXAttributeValue::ExpressionContainer(ec)) => {
            if let Some(Expression::StringLiteral(s)) = ec.expression.as_expression() {
                Some(s.value.display().to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn jsx_attr_usize(val: &Option<JSXAttributeValue<'_>>) -> Option<usize> {
    match val {
        Some(JSXAttributeValue::ExpressionContainer(ec)) => {
            if let Some(Expression::NumericLiteral(n)) = ec.expression.as_expression() {
                Some(n.value as usize)
            } else {
                None
            }
        }
        Some(JSXAttributeValue::StringLiteral(s)) => s.value.as_str().and_then(|v| v.parse::<usize>().ok()),
        _ => None,
    }
}

fn jsx_attr_handler_name(val: &Option<JSXAttributeValue<'_>>, source: &str) -> Option<String> {
    match val {
        Some(JSXAttributeValue::ExpressionContainer(ec)) => {
            if let Some(e) = ec.expression.as_expression() {
                match e {
                    Expression::Identifier(id) => Some(id.name.to_string()),
                    other => Some(slice_text(source, other.span()).trim().to_string()),
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

fn infer_story_feature_from_path(target: &str, rel_path: &str) -> String {
    let p = format!("{target} {rel_path}").replace('\\', "/").to_lowercase();
    let rules: [(&str, &[&str]); 10] = [
        ("Admin", &["/admin", "admin/"]),
        ("Auth", &["/login", "/register", "(auth)", "/auth"]),
        ("Dashboard", &["/dashboard"]),
        ("Decks", &["/decks"]),
        ("Goals", &["/goals"]),
        ("Practice", &["/practice"]),
        ("Dictionary", &["/dictionary"]),
        ("Blog & Content", &["/blog"]),
        ("Resources & Grammar", &["/resources", "/grammar", "/courses", "/level"]),
        ("Profile & Billing", &["/profile", "/pricing", "/settings"]),
    ];
    for (name, pats) in rules {
        if pats.iter().any(|k| p.contains(k)) {
            return name.to_string();
        }
    }
    "App".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_nextjs_route_groups_and_dynamic_params() {
        assert_eq!(
            nextjs_page_route("app/[lang]/(auth)/login/page.tsx"),
            Some(("/[lang]/login".into(), vec!["lang".into()]))
        );
        assert_eq!(
            nextjs_page_route("app/[lang]/(withLayout)/page.tsx"),
            Some(("/[lang]".into(), vec!["lang".into()]))
        );
        assert_eq!(
            nextjs_page_route("src/app/register/page.tsx"),
            Some(("/register".into(), vec![]))
        );
        assert_eq!(nextjs_page_route("app/[lang]/_components/page.tsx"), None);
        assert_eq!(
            nextjs_api_route("app/api/newsletter/route.ts"),
            Some("/api/newsletter".into())
        );
    }
}
