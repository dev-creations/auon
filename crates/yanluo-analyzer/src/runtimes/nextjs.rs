use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use oxc_ast::ast::*;
use yanluo_ir::{
    ApiMethodSchema, ApiParamSchema, ApiResponseSchema, FieldDef, ProjectSpec, RuntimeInfo,
    RuntimeModuleInfo, RuntimeWarningRule, RuntimeWatchConfig,
};

use super::{RuntimeOptions, RuntimePlugin};

pub const MODULE_APP_ROUTER_ROUTES: &str = "nextjs.routes";
pub const MODULE_API_SCHEMA: &str = "nextjs.api_schema";
pub const MODULE_RSC_SANDBOX: &str = "nextjs.rsc_sandbox";
pub const MODULE_DEV_WARNINGS: &str = "nextjs.dev_warnings";

pub struct NextJsRuntimePlugin;

impl NextJsRuntimePlugin {
    pub fn default_info(&self, pkg_json: Option<&serde_json::Value>) -> RuntimeInfo {
        let version = extract_dep_version(pkg_json, "next");
        RuntimeInfo {
            id: self.id().to_string(),
            name: self.name().to_string(),
            version,
            signals: vec!["Manually enabled (yanluo.config.json)".to_string()],
            modules: default_nextjs_modules(),
            watch: Some(default_nextjs_watch_config()),
            warning_rules: default_nextjs_warning_rules(),
        }
    }
}

fn default_nextjs_warning_rules() -> Vec<RuntimeWarningRule> {
    vec![
        RuntimeWarningRule {
            id: "nextjs.dev_perf_negative_timestamp".to_string(),
            source: "any".to_string(),
            match_all: vec![
                "Failed to execute 'measure' on 'Performance'".to_string(),
                "cannot have a negative time stamp".to_string(),
            ],
            label: "Next.js Dev Performance-Track Bug".to_string(),
            reason: "Known Next.js 16 / React 19 dev-mode bug in performance.measure() (occurs only in `next dev`, does not affect production)."
                .to_string(),
            reference: Some("vercel/next.js#99032 · facebook/react#37561".to_string()),
            module_id: Some(MODULE_DEV_WARNINGS.to_string()),
            enabled: true,
        },
        RuntimeWarningRule {
            id: "nextjs.dev_perf_negative_timestamp_gecko".to_string(),
            source: "any".to_string(),
            match_all: vec![
                "Performance.measure".to_string(),
                "cannot be negative".to_string(),
            ],
            label: "Next.js Dev Performance-Track Bug (Firefox)".to_string(),
            reason: "Known Next.js 16 / React 19 dev-mode bug in performance.measure() under Gecko/Firefox (occurs only in `next dev`, does not affect production)."
                .to_string(),
            reference: Some("vercel/next.js#99032 · facebook/react#37561".to_string()),
            module_id: Some(MODULE_DEV_WARNINGS.to_string()),
            enabled: true,
        },
    ]
}

fn default_nextjs_watch_config() -> RuntimeWatchConfig {
    RuntimeWatchConfig {
        watch_paths: vec![
            "app".to_string(),
            "src".to_string(),
            "components".to_string(),
            "services".to_string(),
            "lib".to_string(),
            "prisma".to_string(),
        ],
        ignore_patterns: vec![
            ".next".to_string(),
            ".turbo".to_string(),
            "node_modules".to_string(),
            ".git".to_string(),
            "app/generated".to_string(),
            "dist".to_string(),
            "coverage".to_string(),
            "playwright-report".to_string(),
            "test-results".to_string(),
        ],
        extensions: vec![
            ".ts".to_string(),
            ".tsx".to_string(),
            ".js".to_string(),
            ".jsx".to_string(),
            ".mjs".to_string(),
        ],
        strategy_description: "Next.js App Router Watch: app/api/**/route.ts & services/** → HTTP/API Engine · app/**/page.tsx, components/** & lib/** → Yanluo Core · ignores .next/, app/generated/ & node_modules/."
            .to_string(),
    }
}

fn default_nextjs_modules() -> Vec<RuntimeModuleInfo> {
    vec![
        RuntimeModuleInfo {
            id: MODULE_APP_ROUTER_ROUTES.to_string(),
            name: "App Router Discovery".to_string(),
            description: "Detects app/**/page.tsx, app/api/**/route.ts, layouts, and dynamic [param] segments."
                .to_string(),
            enabled: true,
            stats: None,
        },
        RuntimeModuleInfo {
            id: MODULE_API_SCHEMA.to_string(),
            name: "API Request/Response Schema & Params".to_string(),
            description: "Extracts path params, searchParams.get(), request.json()/Zod body fields, and NextResponse.json() responses per method & status code."
                .to_string(),
            enabled: true,
            stats: None,
        },
        RuntimeModuleInfo {
            id: MODULE_RSC_SANDBOX.to_string(),
            name: "RSC & Next.js Sandbox Shims".to_string(),
            description: "Deterministic shims for next/navigation, next/headers, next/cache, next/image, next/link, and Tailwind CSS."
                .to_string(),
            enabled: true,
            stats: None,
        },
        RuntimeModuleInfo {
            id: MODULE_DEV_WARNINGS.to_string(),
            name: "Next.js Dev-Mode Warning Rules".to_string(),
            description: "Registers known Next.js dev-mode framework bugs (e.g. negative Performance.measure timestamps in next dev) as ⚠ WARN instead of hard app errors."
                .to_string(),
            enabled: true,
            stats: None,
        },
    ]
}

fn extract_dep_version(pkg_json: Option<&serde_json::Value>, pkg_name: &str) -> Option<String> {
    let pkg = pkg_json?;
    for section in ["dependencies", "devDependencies", "peerDependencies"] {
        if let Some(ver) = pkg
            .get(section)
            .and_then(|d| d.get(pkg_name))
            .and_then(|v| v.as_str())
        {
            return Some(ver.trim_start_matches(['^', '~', '=', '>', '<', ' ']).to_string());
        }
    }
    None
}

impl RuntimePlugin for NextJsRuntimePlugin {
    fn id(&self) -> &'static str {
        "nextjs-app-router"
    }

    fn name(&self) -> &'static str {
        "Next.js (App Router)"
    }

    fn default_info(&self, pkg_json: Option<&serde_json::Value>) -> RuntimeInfo {
        NextJsRuntimePlugin::default_info(self, pkg_json)
    }

    fn detect(&self, root: &Path, pkg_json: Option<&serde_json::Value>) -> Option<RuntimeInfo> {
        let next_ver = extract_dep_version(pkg_json, "next");
        let has_next_config = ["next.config.ts", "next.config.mjs", "next.config.js", "next.config.cjs"]
            .iter()
            .find(|f| root.join(f).exists())
            .copied();
        let has_app_dir = if root.join("app").is_dir() {
            Some("app/")
        } else if root.join("src/app").is_dir() {
            Some("src/app/")
        } else {
            None
        };

        if next_ver.is_none() && has_next_config.is_none() {
            return None;
        }

        let mut signals = Vec::new();
        if let Some(ref v) = next_ver {
            signals.push(format!("package.json: next@{v}"));
        }
        if let Some(cfg) = has_next_config {
            signals.push(cfg.to_string());
        }
        if let Some(app_d) = has_app_dir {
            signals.push(format!("App Router ({app_d})"));
        }
        if let Some(react_v) = extract_dep_version(pkg_json, "react") {
            signals.push(format!("react@{react_v}"));
        }
        if extract_dep_version(pkg_json, "better-auth").is_some() {
            signals.push("better-auth".to_string());
        }
        if extract_dep_version(pkg_json, "zod").is_some() {
            signals.push("zod".to_string());
        }
        if extract_dep_version(pkg_json, "prisma").is_some()
            || extract_dep_version(pkg_json, "@prisma/client").is_some()
        {
            signals.push("prisma".to_string());
        }

        Some(RuntimeInfo {
            id: self.id().to_string(),
            name: self.name().to_string(),
            version: next_ver,
            signals,
            modules: default_nextjs_modules(),
            watch: Some(default_nextjs_watch_config()),
            warning_rules: default_nextjs_warning_rules(),
        })
    }

    fn extract_api_method_schemas(
        &self,
        route: &str,
        source: &str,
        program: &Program<'_>,
        opts: &RuntimeOptions,
    ) -> Vec<ApiMethodSchema> {
        if !opts.is_module_enabled(MODULE_API_SCHEMA) {
            return Vec::new();
        }
        extract_nextjs_api_schemas(route, source, program)
    }

    fn enrich_stats(&self, info: &mut RuntimeInfo, spec: &ProjectSpec, _opts: &RuntimeOptions) {
        let total_params: usize = spec
            .api_routes
            .iter()
            .flat_map(|r| r.method_schemas.iter())
            .map(|m| m.path_params.len() + m.query_params.len() + m.body_fields.len())
            .sum();
        let total_methods: usize = spec
            .api_routes
            .iter()
            .map(|r| r.method_schemas.len())
            .sum();

        for m in &mut info.modules {
            match m.id.as_str() {
                MODULE_APP_ROUTER_ROUTES => {
                    m.stats = Some(format!(
                        "{} pages · {} API routes",
                        spec.pages.len(),
                        spec.api_routes.len()
                    ));
                }
                MODULE_API_SCHEMA => {
                    m.stats = Some(if m.enabled {
                        format!("{total_methods} handlers · {total_params} params/fields")
                    } else {
                        "Disabled".to_string()
                    });
                }
                MODULE_RSC_SANDBOX => {
                    let rsc_count = spec.pages.iter().filter(|p| p.is_async_rsc).count();
                    m.stats = Some(format!(
                        "{rsc_count} RSC pages · {} CSS files",
                        spec.stylesheets.len()
                    ));
                }
                MODULE_DEV_WARNINGS => {
                    let active_rules = info
                        .warning_rules
                        .iter()
                        .filter(|r| r.module_id.as_deref() == Some(MODULE_DEV_WARNINGS) && r.enabled)
                        .count();
                    m.stats = Some(if m.enabled && active_rules > 0 {
                        format!(
                            "{active_rules} active {}",
                            if active_rules == 1 { "warning rule" } else { "warning rules" }
                        )
                    } else {
                        "Disabled".to_string()
                    });
                }
                _ => {}
            }
        }
    }
}

const HTTP_METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// Extracts the typed request/response schema directly from the OXC AST for each exported
/// Next.js route handler (`GET`, `POST`, …) (path params, query params, body fields, responses).
pub fn extract_nextjs_api_schemas(
    route: &str,
    source: &str,
    program: &Program<'_>,
) -> Vec<ApiMethodSchema> {
    // 1. Collect file-level Zod `z.object({ ... })` definitions so `.safeParse(body)` resolves cleanly
    let zod_objects = collect_zod_object_schemas(program);
    // 2. Extract dynamic path params from route template (`/api/levels/[levelSlug]`)
    let base_path_params = extract_path_params(route);

    let mut schemas = Vec::new();

    for stmt in &program.body {
        let Statement::ExportDeclaration(exp) = stmt else {
            continue;
        };
        let decl = &exp.declaration;

        match decl {
            Declaration::FunctionDeclaration(f) => {
                let Some(id) = &f.id else { continue };
                let method = id.name.as_str();
                if !HTTP_METHODS.contains(&method) {
                    continue;
                }
                let Some(body) = &f.body else { continue };
                let fn_src = slice_span(source, f.span);
                let schema = analyze_handler_body(
                    method,
                    &body.statements,
                    None,
                    fn_src,
                    &base_path_params,
                    &zod_objects,
                );
                schemas.push(schema);
            }
            Declaration::VariableDeclaration(vd) => {
                for d in &vd.declarations {
                    let BindingPattern::BindingIdentifier(id) = &d.id else {
                        continue;
                    };
                    let method = id.name.as_str();
                    if !HTTP_METHODS.contains(&method) {
                        continue;
                    }
                    let Some(init) = &d.init else { continue };
                    let fn_src = slice_span(source, d.span);
                    match init {
                        Expression::ArrowFunctionExpression(af) => {
                            let (stmts, expr) = match af.body.as_function_body() {
                                Some(body) => (body.statements.as_slice(), None),
                                None => (&[][..], af.body.as_expression()),
                            };
                            let schema = analyze_handler_body(
                                method,
                                stmts,
                                expr,
                                fn_src,
                                &base_path_params,
                                &zod_objects,
                            );
                            schemas.push(schema);
                        }
                        Expression::FunctionExpression(fe) => {
                            if let Some(body) = &fe.body {
                                let schema = analyze_handler_body(
                                    method,
                                    &body.statements,
                                    None,
                                    fn_src,
                                    &base_path_params,
                                    &zod_objects,
                                );
                                schemas.push(schema);
                            }
                        }
                        _ => {
                            schemas.push(ApiMethodSchema {
                                method: method.to_string(),
                                requires_auth: false,
                                path_params: base_path_params.clone(),
                                query_params: Vec::new(),
                                body_fields: Vec::new(),
                                responses: vec![ApiResponseSchema {
                                    status: 200,
                                    fields: Vec::new(),
                                    error_example: None,
                                }],
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    schemas
}

fn slice_span(source: &str, span: oxc_span::Span) -> &str {
    let s = (span.start as usize).min(source.len());
    let e = (span.end as usize).min(source.len());
    if s <= e { &source[s..e] } else { "" }
}

fn extract_path_params(route: &str) -> Vec<ApiParamSchema> {
    let mut params = Vec::new();
    for seg in route.split('/') {
        let trimmed = seg.trim();
        let (name, is_optional) = if let Some(inner) = trimmed.strip_prefix("[[...").and_then(|s| s.strip_suffix("]]")) {
            (inner, true)
        } else if let Some(inner) = trimmed.strip_prefix("[...").and_then(|s| s.strip_suffix(']')) {
            (inner, false)
        } else if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            (inner, false)
        } else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let lower = name.to_lowercase();
        let is_num = lower == "id" || lower.ends_with("id");
        let ty = if is_num { "number" } else { "string" }.to_string();
        let example = if is_num {
            "1".to_string()
        } else if lower.contains("slug") {
            "hsk-1".to_string()
        } else if lower == "lang" || lower == "locale" {
            "en".to_string()
        } else {
            "sample".to_string()
        };
        params.push(ApiParamSchema {
            name: name.to_string(),
            ty,
            required: !is_optional,
            example: Some(example),
            source: "segment".to_string(),
        });
    }
    params
}

fn collect_zod_object_schemas(program: &Program<'_>) -> BTreeMap<String, Vec<ApiParamSchema>> {
    let mut map = BTreeMap::new();
    for stmt in &program.body {
        let decl = match stmt {
            Statement::VariableDeclaration(vd) => Some(vd.as_ref()),
            Statement::ExportDeclaration(exp) => match &exp.declaration {
                Declaration::VariableDeclaration(vd) => Some(vd.as_ref()),
                _ => None,
            },
            _ => None,
        };
        let Some(vd) = decl else { continue };
        for d in &vd.declarations {
            let BindingPattern::BindingIdentifier(id) = &d.id else {
                continue;
            };
            let Some(init) = &d.init else { continue };
            if let Some(fields) = parse_zod_object_expr(init) {
                map.insert(id.name.to_string(), fields);
            }
        }
    }
    map
}

fn parse_zod_object_expr(expr: &Expression<'_>) -> Option<Vec<ApiParamSchema>> {
    let call = match expr {
        Expression::CallExpression(c) => c,
        _ => return None,
    };
    // Unwrap chained refinements like `z.object({...}).refine(...)`
    if let Expression::StaticMemberExpression(mem) = &call.callee {
        let prop = mem.property.name.as_str();
        if prop == "object" {
            let first = call.arguments.first()?.as_expression()?;
            if let Expression::ObjectExpression(obj) = first {
                return Some(parse_zod_object_literal(obj));
            }
        } else {
            return parse_zod_object_expr(&mem.object);
        }
    }
    None
}

fn parse_zod_object_literal(obj: &ObjectExpression<'_>) -> Vec<ApiParamSchema> {
    let mut fields = Vec::new();
    for prop in &obj.properties {
        let ObjectPropertyKind::ObjectProperty(p) = prop else {
            continue;
        };
        let Some(name) = property_key_name(&p.key) else {
            continue;
        };
        let (ty, required) = infer_zod_field_type(&p.value);
        let example = sample_value_for_field(&name, &ty);
        fields.push(ApiParamSchema {
            name,
            ty,
            required,
            example: Some(example),
            source: "zod".to_string(),
        });
    }
    fields
}

fn infer_zod_field_type(expr: &Expression<'_>) -> (String, bool) {
    let mut required = true;
    let mut ty = "string".to_string();
    let mut cur = expr;
    while let Expression::CallExpression(c) = cur {
        if let Expression::StaticMemberExpression(mem) = &c.callee {
            match mem.property.name.as_str() {
                "optional" | "nullable" | "nullish" | "default" => required = false,
                "number" | "int" => ty = "number".to_string(),
                "boolean" => ty = "boolean".to_string(),
                "array" => ty = "array".to_string(),
                "object" | "record" => ty = "object".to_string(),
                "string" | "email" | "url" | "uuid" | "enum" => ty = "string".to_string(),
                _ => {}
            }
            cur = &mem.object;
        } else {
            break;
        }
    }
    (ty, required)
}

#[derive(Default)]
struct HandlerCollector {
    query_params: BTreeMap<String, ApiParamSchema>,
    query_var_to_param: BTreeMap<String, String>,
    body_vars: BTreeSet<String>,
    body_fields: BTreeMap<String, ApiParamSchema>,
    body_field_vars: BTreeMap<String, String>,
    responses: BTreeMap<u16, ResponseAccum>,
    requires_auth: bool,
    used_zod_schemas: BTreeSet<String>,
    guarded_400_vars: BTreeSet<String>,
    guarded_400_props: BTreeSet<String>,
}

#[derive(Default)]
struct ResponseAccum {
    fields: BTreeMap<String, FieldDef>,
    error_example: Option<String>,
}

fn analyze_handler_body(
    method: &str,
    stmts: &[Statement<'_>],
    expr: Option<&Expression<'_>>,
    fn_src: &str,
    base_path_params: &[ApiParamSchema],
    zod_objects: &BTreeMap<String, Vec<ApiParamSchema>>,
) -> ApiMethodSchema {
    let mut col = HandlerCollector::default();
    for s in stmts {
        col.visit_stmt(s);
    }
    if let Some(e) = expr {
        col.visit_expr(e);
    }

    // Refine path param types based on handler code (e.g. `Number.parseInt(id)` -> number)
    let mut path_params = base_path_params.to_vec();
    for p in &mut path_params {
        if fn_src.contains(&format!("parseInt({}", p.name))
            || fn_src.contains(&format!("Number({}", p.name))
        {
            p.ty = "number".to_string();
            p.example = Some("1".to_string());
        }
    }

    // Merge referenced file-level Zod schemas into body_fields
    for zname in &col.used_zod_schemas {
        if let Some(zfields) = zod_objects.get(zname) {
            for f in zfields {
                col.body_fields.insert(f.name.clone(), f.clone());
            }
        }
    }

    // Mark guarded variables as required
    for (var_name, param_name) in &col.query_var_to_param {
        if col.guarded_400_vars.contains(var_name) {
            if let Some(p) = col.query_params.get_mut(param_name) {
                p.required = true;
            }
        }
    }
    for (var_name, field_name) in &col.body_field_vars {
        if col.guarded_400_vars.contains(var_name) {
            if let Some(f) = col.body_fields.get_mut(field_name) {
                f.required = true;
            }
        }
    }
    for prop_name in &col.guarded_400_props {
        if let Some(f) = col.body_fields.get_mut(prop_name) {
            f.required = true;
        }
    }

    let requires_auth = col.requires_auth
        || col.responses.contains_key(&401)
        || fn_src.contains("requireApiUserId")
        || fn_src.contains("getSession")
        || fn_src.contains("requireAdmin")
        || fn_src.contains("requireAuth");

    let mut responses: Vec<ApiResponseSchema> = col
        .responses
        .into_iter()
        .map(|(status, acc)| ApiResponseSchema {
            status,
            fields: acc.fields.into_values().collect(),
            error_example: acc.error_example,
        })
        .collect();
    if responses.is_empty() {
        responses.push(ApiResponseSchema {
            status: 200,
            fields: Vec::new(),
            error_example: None,
        });
    }

    ApiMethodSchema {
        method: method.to_string(),
        requires_auth,
        path_params,
        query_params: col.query_params.into_values().collect(),
        body_fields: col.body_fields.into_values().collect(),
        responses,
    }
}

impl HandlerCollector {
    fn visit_stmt(&mut self, stmt: &Statement<'_>) {
        match stmt {
            Statement::VariableDeclaration(vd) => {
                for d in &vd.declarations {
                    if let Some(init) = &d.init {
                        self.visit_var_decl(&d.id, init);
                    }
                }
            }
            Statement::ExpressionStatement(es) => {
                self.visit_expr(&es.expression);
            }
            Statement::ReturnStatement(ret) => {
                if let Some(arg) = &ret.argument {
                    self.visit_expr(arg);
                }
            }
            Statement::IfStatement(ifs) => {
                self.visit_expr(&ifs.test);
                if stmt_returns_status(&ifs.consequent, 400) {
                    collect_tested_identifiers(&ifs.test, &mut self.guarded_400_vars, &mut self.guarded_400_props);
                }
                self.visit_stmt(&ifs.consequent);
                if let Some(alt) = &ifs.alternate {
                    self.visit_stmt(alt);
                }
            }
            Statement::BlockStatement(blk) => {
                for s in &blk.body {
                    self.visit_stmt(s);
                }
            }
            Statement::TryStatement(ts) => {
                for s in &ts.block.body {
                    self.visit_stmt(s);
                }
                if let Some(h) = &ts.handler {
                    for s in &h.body.body {
                        self.visit_stmt(s);
                    }
                }
                if let Some(fin) = &ts.finalizer {
                    for s in &fin.body {
                        self.visit_stmt(s);
                    }
                }
            }
            Statement::SwitchStatement(sw) => {
                self.visit_expr(&sw.discriminant);
                for c in &sw.cases {
                    for s in &c.consequent {
                        self.visit_stmt(s);
                    }
                }
            }
            Statement::ForStatement(fs) => self.visit_stmt(&fs.body),
            Statement::ForOfStatement(fs) => self.visit_stmt(&fs.body),
            Statement::ForInStatement(fs) => self.visit_stmt(&fs.body),
            Statement::WhileStatement(ws) => self.visit_stmt(&ws.body),
            _ => {}
        }
    }

    fn visit_var_decl(&mut self, pattern: &BindingPattern<'_>, init: &Expression<'_>) {
        // 1. Check inline Zod `const schema = z.object(...)` inside handler
        if let BindingPattern::BindingIdentifier(id) = pattern {
            if let Some(fields) = parse_zod_object_expr(init) {
                for f in fields {
                    self.body_fields.insert(f.name.clone(), f);
                }
                let _ = id;
            }
        }

        // 2. Check `await request.json()` or alias of body variable (`const record = body && ... ? body : {}`)
        if is_request_json_expr(init) {
            match pattern {
                BindingPattern::BindingIdentifier(id) => {
                    self.body_vars.insert(id.name.to_string());
                }
                BindingPattern::ObjectPattern(obj) => {
                    for prop in &obj.properties {
                        if let Some(name) = property_key_name(&prop.key) {
                            let ty = infer_type_from_name(&name);
                            let required = !matches!(prop.value, BindingPattern::AssignmentPattern(_));
                            self.upsert_body_field(&name, &ty, required, "request.json");
                            if let BindingPattern::BindingIdentifier(var_id) = &prop.value {
                                self.body_field_vars.insert(var_id.name.to_string(), name);
                            }
                        }
                    }
                }
                _ => {}
            }
        } else if let BindingPattern::BindingIdentifier(id) = pattern {
            if expr_aliases_body_var(init, &self.body_vars) {
                self.body_vars.insert(id.name.to_string());
            }

            // 3. Check `const vocableId = Number.parseInt(new URL(request.url).searchParams.get("vocableId") ?? "", 10)`
            if let Some((param_name, inferred_ty)) = extract_search_param_from_expr(init) {
                let is_num = inferred_ty == "number" || expr_parses_number(init);
                let is_bool = inferred_ty == "boolean" || expr_parses_boolean(init);
                let final_ty = if is_num {
                    "number".to_string()
                } else if is_bool {
                    "boolean".to_string()
                } else {
                    inferred_ty
                };
                self.upsert_query_param(&param_name, &final_ty, false);
                self.query_var_to_param.insert(id.name.to_string(), param_name);
            }

            // 4. Check `const name = typeof record.name === "string" ? record.name.trim() : ""`
            if let Some((field_name, field_ty)) = extract_body_prop_from_expr(init, &self.body_vars) {
                self.upsert_body_field(&field_name, &field_ty, false, "request.json");
                self.body_field_vars.insert(id.name.to_string(), field_name);
            }
        } else if let BindingPattern::ObjectPattern(obj) = pattern {
            if expr_aliases_body_var(init, &self.body_vars) {
                for prop in &obj.properties {
                    if let Some(name) = property_key_name(&prop.key) {
                        let ty = infer_type_from_name(&name);
                        let required = !matches!(prop.value, BindingPattern::AssignmentPattern(_));
                        self.upsert_body_field(&name, &ty, required, "request.json");
                    }
                }
            }
        }

        self.visit_expr(init);
    }

    fn visit_expr(&mut self, expr: &Expression<'_>) {
        match expr {
            Expression::AssignmentExpression(assign) => {
                if is_request_json_expr(&assign.right) {
                    if let AssignmentTarget::AssignmentTargetIdentifier(id) = &assign.left {
                        self.body_vars.insert(id.name.to_string());
                    }
                }
                self.visit_expr(&assign.right);
            }
            Expression::AwaitExpression(aw) => self.visit_expr(&aw.argument),
            Expression::ParenthesizedExpression(p) => self.visit_expr(&p.expression),
            Expression::TSAsExpression(a) => self.visit_expr(&a.expression),
            Expression::TSSatisfiesExpression(a) => self.visit_expr(&a.expression),
            Expression::TSNonNullExpression(a) => self.visit_expr(&a.expression),
            Expression::UnaryExpression(u) => self.visit_expr(&u.argument),
            Expression::LogicalExpression(l) => {
                self.visit_expr(&l.left);
                self.visit_expr(&l.right);
            }
            Expression::BinaryExpression(b) => {
                self.visit_expr(&b.left);
                self.visit_expr(&b.right);
            }
            Expression::ConditionalExpression(c) => {
                self.visit_expr(&c.test);
                self.visit_expr(&c.consequent);
                self.visit_expr(&c.alternate);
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
            Expression::NewExpression(ne) => {
                self.inspect_new_response(ne);
                for arg in &ne.arguments {
                    if let Some(e) = arg.as_expression() {
                        self.visit_expr(e);
                    }
                }
            }
            Expression::StaticMemberExpression(mem) => {
                if let Expression::Identifier(obj_id) = &mem.object {
                    if self.body_vars.contains(obj_id.name.as_str()) {
                        let prop = mem.property.name.as_str();
                        if !matches!(prop, "toString" | "valueOf" | "hasOwnProperty" | "length") {
                            let ty = infer_type_from_name(prop);
                            self.upsert_body_field(prop, &ty, false, "request.json");
                        }
                    }
                }
                self.visit_expr(&mem.object);
            }
            Expression::ArrayExpression(arr) => {
                for el in &arr.elements {
                    if let Some(e) = el.as_expression() {
                        self.visit_expr(e);
                    }
                }
            }
            Expression::ObjectExpression(obj) => {
                for prop in &obj.properties {
                    if let ObjectPropertyKind::ObjectProperty(p) = prop {
                        self.visit_expr(&p.value);
                    }
                }
            }
            _ => {}
        }
    }

    fn inspect_call(&mut self, call: &CallExpression<'_>) {
        // 1. Detect `searchParams.get("foo")` / `searchParams.getAll("foo")`
        if let Some((param_name, ty)) = extract_direct_search_param_call(call) {
            self.upsert_query_param(&param_name, &ty, false);
        }

        // 2. Detect `Schema.safeParse(...)` / `Schema.parse(...)`
        if let Expression::StaticMemberExpression(mem) = &call.callee {
            let prop = mem.property.name.as_str();
            if prop == "safeParse" || prop == "parse" {
                if let Expression::Identifier(id) = &mem.object {
                    self.used_zod_schemas.insert(id.name.to_string());
                } else if let Some(fields) = parse_zod_object_expr(&mem.object) {
                    for f in fields {
                        self.body_fields.insert(f.name.clone(), f);
                    }
                }
            }

            // 3. Detect `NextResponse.json(body, { status })` or `Response.json(body, { status })`
            if prop == "json" {
                if let Expression::Identifier(obj_id) = &mem.object {
                    if obj_id.name == "NextResponse" || obj_id.name == "Response" {
                        let status = call
                            .arguments
                            .get(1)
                            .and_then(|a| a.as_expression())
                            .and_then(extract_status_from_init)
                            .unwrap_or(200);
                        let acc = self.responses.entry(status).or_default();
                        if let Some(body_expr) = call.arguments.first().and_then(|a| a.as_expression()) {
                            collect_response_body_fields(body_expr, acc);
                        }
                    }
                }
            }

            // 4. Auth helper detection
            if matches!(prop, "getSession" | "requireSession" | "requireAdmin") {
                self.requires_auth = true;
            }
        } else if let Expression::Identifier(id) = &call.callee {
            let n = id.name.as_str();
            if n.contains("requireApiUser") || n.contains("requireAdmin") || n.contains("requireAuth") || n.contains("getSession") {
                self.requires_auth = true;
            }
        }
    }

    fn inspect_new_response(&mut self, ne: &NewExpression<'_>) {
        let Expression::Identifier(id) = &ne.callee else {
            return;
        };
        if id.name != "Response" && id.name != "NextResponse" {
            return;
        }
        let status = ne
            .arguments
            .get(1)
            .and_then(|a| a.as_expression())
            .and_then(extract_status_from_init)
            .unwrap_or(200);
        self.responses.entry(status).or_default();
    }

    fn upsert_query_param(&mut self, name: &str, ty: &str, required: bool) {
        let entry = self
            .query_params
            .entry(name.to_string())
            .or_insert_with(|| ApiParamSchema {
                name: name.to_string(),
                ty: ty.to_string(),
                required,
                example: Some(sample_value_for_field(name, ty)),
                source: "searchParams".to_string(),
            });
        if ty != "string" && entry.ty == "string" {
            entry.ty = ty.to_string();
            entry.example = Some(sample_value_for_field(name, ty));
        }
        if required {
            entry.required = true;
        }
    }

    fn upsert_body_field(&mut self, name: &str, ty: &str, required: bool, source: &str) {
        let entry = self
            .body_fields
            .entry(name.to_string())
            .or_insert_with(|| ApiParamSchema {
                name: name.to_string(),
                ty: ty.to_string(),
                required,
                example: Some(sample_value_for_field(name, ty)),
                source: source.to_string(),
            });
        if ty != "string" && entry.ty == "string" {
            entry.ty = ty.to_string();
            entry.example = Some(sample_value_for_field(name, ty));
        }
        if required {
            entry.required = true;
        }
    }
}

fn collect_response_body_fields(expr: &Expression<'_>, acc: &mut ResponseAccum) {
    match expr {
        Expression::ObjectExpression(obj) => {
            for prop in &obj.properties {
                let ObjectPropertyKind::ObjectProperty(p) = prop else {
                    continue;
                };
                let Some(key) = property_key_name(&p.key) else {
                    continue;
                };
                let ty = infer_expr_value_type(&key, &p.value);
                if key == "error" {
                    if let Expression::StringLiteral(s) = &p.value {
                        if acc.error_example.is_none() {
                            acc.error_example = Some(s.value.display().to_string());
                        }
                    }
                }
                acc.fields.entry(key.clone()).or_insert(FieldDef {
                    name: key,
                    ty,
                    optional: false,
                });
            }
        }
        Expression::ParenthesizedExpression(p) => collect_response_body_fields(&p.expression, acc),
        Expression::TSAsExpression(a) => collect_response_body_fields(&a.expression, acc),
        _ => {}
    }
}

fn infer_expr_value_type(key: &str, expr: &Expression<'_>) -> String {
    match expr {
        Expression::StringLiteral(_) | Expression::TemplateLiteral(_) => "string".to_string(),
        Expression::NumericLiteral(_) => "number".to_string(),
        Expression::BooleanLiteral(_) => "boolean".to_string(),
        Expression::ArrayExpression(_) => "array".to_string(),
        Expression::ObjectExpression(_) => "object".to_string(),
        _ => infer_type_from_name(key),
    }
}

fn infer_type_from_name(name: &str) -> String {
    let lower = name.to_lowercase();
    if lower == "id"
        || lower.ends_with("vocableid")
        || lower.ends_with("count")
        || lower.ends_with("limit")
        || lower.ends_with("offset")
        || lower.ends_with("page")
        || lower.ends_with("rating")
        || lower.ends_with("score")
        || lower == "amount"
    {
        "number".to_string()
    } else if lower.starts_with("is")
        || lower.starts_with("has")
        || lower.starts_with("contains")
        || lower.ends_with("enabled")
        || lower == "ok"
        || lower == "checked"
    {
        "boolean".to_string()
    } else if lower.ends_with("s")
        && !matches!(lower.as_str(), "status" | "address" | "progress" | "class" | "alias")
        && (lower.contains("deck")
            || lower.contains("item")
            || lower.contains("vocable")
            || lower.contains("level")
            || lower.contains("tag")
            || lower.contains("list")
            || lower.contains("result"))
    {
        "array".to_string()
    } else {
        "string".to_string()
    }
}

fn sample_value_for_field(name: &str, ty: &str) -> String {
    let lower = name.to_lowercase();
    match ty {
        "number" => {
            if lower.contains("limit") {
                "10".to_string()
            } else if lower.contains("offset") {
                "0".to_string()
            } else {
                "1".to_string()
            }
        }
        "boolean" => "true".to_string(),
        "array" => "[]".to_string(),
        "object" => "{}".to_string(),
        _ => {
            if lower.contains("email") {
                "learner@huatong.app".to_string()
            } else if lower.contains("slug") {
                "hsk-1".to_string()
            } else if lower == "lang" || lower == "locale" || lower == "language" {
                "en".to_string()
            } else if lower == "q" || lower == "query" || lower == "search" {
                "ni hao".to_string()
            } else if lower.contains("name") {
                "HSK 1 Basics".to_string()
            } else if lower.ends_with("id") {
                "1".to_string()
            } else {
                "sample".to_string()
            }
        }
    }
}

fn is_request_json_expr(expr: &Expression<'_>) -> bool {
    match expr {
        Expression::AwaitExpression(aw) => is_request_json_expr(&aw.argument),
        Expression::ParenthesizedExpression(p) => is_request_json_expr(&p.expression),
        Expression::TSAsExpression(a) => is_request_json_expr(&a.expression),
        Expression::CallExpression(c) => {
            if let Expression::StaticMemberExpression(mem) = &c.callee {
                return mem.property.name == "json";
            }
            false
        }
        _ => false,
    }
}

fn expr_aliases_body_var(expr: &Expression<'_>, body_vars: &BTreeSet<String>) -> bool {
    if body_vars.is_empty() {
        return false;
    }
    match expr {
        Expression::Identifier(id) => body_vars.contains(id.name.as_str()),
        Expression::TSAsExpression(a) => expr_aliases_body_var(&a.expression, body_vars),
        Expression::ParenthesizedExpression(p) => expr_aliases_body_var(&p.expression, body_vars),
        Expression::ConditionalExpression(c) => {
            expr_aliases_body_var(&c.consequent, body_vars)
                || expr_aliases_body_var(&c.alternate, body_vars)
        }
        Expression::LogicalExpression(l) => {
            expr_aliases_body_var(&l.left, body_vars) || expr_aliases_body_var(&l.right, body_vars)
        }
        _ => false,
    }
}

fn extract_direct_search_param_call(call: &CallExpression<'_>) -> Option<(String, String)> {
    let Expression::StaticMemberExpression(mem) = &call.callee else {
        return None;
    };
    let prop = mem.property.name.as_str();
    if prop != "get" && prop != "getAll" {
        return None;
    }
    let is_search_params = match &mem.object {
        Expression::StaticMemberExpression(inner) => inner.property.name == "searchParams",
        Expression::Identifier(id) => {
            let n = id.name.to_lowercase();
            n.contains("searchparam") || n == "params" || n == "query"
        }
        _ => false,
    };
    if !is_search_params {
        return None;
    }
    let first = call.arguments.first()?.as_expression()?;
    let Expression::StringLiteral(lit) = first else {
        return None;
    };
    let name = lit.value.display().to_string();
    let ty = if prop == "getAll" {
        "array".to_string()
    } else {
        infer_type_from_name(&name)
    };
    Some((name, ty))
}

fn extract_search_param_from_expr(expr: &Expression<'_>) -> Option<(String, String)> {
    match expr {
        Expression::CallExpression(c) => {
            if let Some(found) = extract_direct_search_param_call(c) {
                return Some(found);
            }
            for arg in &c.arguments {
                if let Some(e) = arg.as_expression() {
                    if let Some(found) = extract_search_param_from_expr(e) {
                        return Some(found);
                    }
                }
            }
            extract_search_param_from_expr(&c.callee)
        }
        Expression::StaticMemberExpression(m) => extract_search_param_from_expr(&m.object),
        Expression::LogicalExpression(l) => {
            extract_search_param_from_expr(&l.left).or_else(|| extract_search_param_from_expr(&l.right))
        }
        Expression::ParenthesizedExpression(p) => extract_search_param_from_expr(&p.expression),
        Expression::TSAsExpression(a) => extract_search_param_from_expr(&a.expression),
        Expression::ConditionalExpression(c) => extract_search_param_from_expr(&c.test)
            .or_else(|| extract_search_param_from_expr(&c.consequent))
            .or_else(|| extract_search_param_from_expr(&c.alternate)),
        _ => None,
    }
}

fn expr_parses_number(expr: &Expression<'_>) -> bool {
    match expr {
        Expression::CallExpression(c) => match &c.callee {
            Expression::Identifier(id) => matches!(id.name.as_str(), "Number" | "parseInt" | "parseFloat"),
            Expression::StaticMemberExpression(m) => {
                matches!(m.property.name.as_str(), "parseInt" | "parseFloat")
            }
            _ => false,
        },
        Expression::ConditionalExpression(c) => {
            expr_parses_number(&c.consequent) || expr_parses_number(&c.alternate)
        }
        _ => false,
    }
}

fn expr_parses_boolean(expr: &Expression<'_>) -> bool {
    match expr {
        Expression::BinaryExpression(b) => {
            matches!(&b.right, Expression::StringLiteral(s) if s.value == "true" || s.value == "false" || s.value == "1")
        }
        _ => false,
    }
}

fn extract_body_prop_from_expr(
    expr: &Expression<'_>,
    body_vars: &BTreeSet<String>,
) -> Option<(String, String)> {
    if body_vars.is_empty() {
        return None;
    }
    match expr {
        Expression::StaticMemberExpression(mem) => {
            if let Expression::Identifier(id) = &mem.object {
                if body_vars.contains(id.name.as_str()) {
                    let prop = mem.property.name.to_string();
                    return Some((prop.clone(), infer_type_from_name(&prop)));
                }
            }
            extract_body_prop_from_expr(&mem.object, body_vars)
        }
        Expression::ConditionalExpression(c) => {
            let prop = extract_body_prop_from_expr(&c.test, body_vars)
                .or_else(|| extract_body_prop_from_expr(&c.consequent, body_vars))
                .or_else(|| extract_body_prop_from_expr(&c.alternate, body_vars))?;
            let ty = extract_typeof_type(&c.test).unwrap_or(prop.1);
            Some((prop.0, ty))
        }
        Expression::CallExpression(c) => {
            let mut found = extract_body_prop_from_expr(&c.callee, body_vars);
            if found.is_none() {
                for arg in &c.arguments {
                    if let Some(e) = arg.as_expression() {
                        if let Some(p) = extract_body_prop_from_expr(e, body_vars) {
                            found = Some(p);
                            break;
                        }
                    }
                }
            }
            let (name, ty) = found?;
            let final_ty = if expr_parses_number(expr) {
                "number".to_string()
            } else {
                ty
            };
            Some((name, final_ty))
        }
        Expression::LogicalExpression(l) => extract_body_prop_from_expr(&l.left, body_vars)
            .or_else(|| extract_body_prop_from_expr(&l.right, body_vars)),
        Expression::BinaryExpression(b) => extract_body_prop_from_expr(&b.left, body_vars)
            .or_else(|| extract_body_prop_from_expr(&b.right, body_vars)),
        Expression::UnaryExpression(u) => extract_body_prop_from_expr(&u.argument, body_vars),
        Expression::ParenthesizedExpression(p) => extract_body_prop_from_expr(&p.expression, body_vars),
        Expression::TSAsExpression(a) => extract_body_prop_from_expr(&a.expression, body_vars),
        _ => None,
    }
}

fn extract_typeof_type(expr: &Expression<'_>) -> Option<String> {
    if let Expression::BinaryExpression(b) = expr {
        if matches!(&b.left, Expression::UnaryExpression(u) if u.operator == UnaryOperator::Typeof) {
            if let Expression::StringLiteral(s) = &b.right {
                return Some(s.value.display().to_string());
            }
        }
    }
    None
}

fn extract_status_from_init(expr: &Expression<'_>) -> Option<u16> {
    let Expression::ObjectExpression(obj) = expr else {
        return None;
    };
    for prop in &obj.properties {
        let ObjectPropertyKind::ObjectProperty(p) = prop else {
            continue;
        };
        if property_key_name(&p.key).as_deref() == Some("status") {
            if let Expression::NumericLiteral(n) = &p.value {
                return Some(n.value as u16);
            }
        }
    }
    None
}

fn property_key_name(key: &PropertyKey<'_>) -> Option<String> {
    match key {
        PropertyKey::StaticIdentifier(id) => Some(id.name.to_string()),
        PropertyKey::StringLiteral(s) => Some(s.value.display().to_string()),
        _ => None,
    }
}

fn stmt_returns_status(stmt: &Statement<'_>, expected: u16) -> bool {
    match stmt {
        Statement::BlockStatement(blk) => blk.body.iter().any(|s| stmt_returns_status(s, expected)),
        Statement::ReturnStatement(ret) => ret
            .argument
            .as_ref()
            .map(|e| expr_has_status(e, expected))
            .unwrap_or(false),
        _ => false,
    }
}

fn expr_has_status(expr: &Expression<'_>, expected: u16) -> bool {
    match expr {
        Expression::CallExpression(c) => c
            .arguments
            .get(1)
            .and_then(|a| a.as_expression())
            .and_then(extract_status_from_init)
            == Some(expected),
        Expression::NewExpression(ne) => ne
            .arguments
            .get(1)
            .and_then(|a| a.as_expression())
            .and_then(extract_status_from_init)
            == Some(expected),
        _ => false,
    }
}

fn collect_tested_identifiers(
    expr: &Expression<'_>,
    vars: &mut BTreeSet<String>,
    props: &mut BTreeSet<String>,
) {
    match expr {
        Expression::Identifier(id) => {
            vars.insert(id.name.to_string());
        }
        Expression::StaticMemberExpression(m) => {
            props.insert(m.property.name.to_string());
            collect_tested_identifiers(&m.object, vars, props);
        }
        Expression::UnaryExpression(u) => collect_tested_identifiers(&u.argument, vars, props),
        Expression::BinaryExpression(b) => {
            collect_tested_identifiers(&b.left, vars, props);
            collect_tested_identifiers(&b.right, vars, props);
        }
        Expression::LogicalExpression(l) => {
            collect_tested_identifiers(&l.left, vars, props);
            collect_tested_identifiers(&l.right, vars, props);
        }
        Expression::CallExpression(c) => {
            for arg in &c.arguments {
                if let Some(e) = arg.as_expression() {
                    collect_tested_identifiers(e, vars, props);
                }
            }
        }
        Expression::ParenthesizedExpression(p) => collect_tested_identifiers(&p.expression, vars, props),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxc_allocator::Allocator;
    use oxc_parser::Parser;
    use oxc_span::SourceType;

    #[test]
    fn extracts_nextjs_decks_get_query_and_post_body_schemas() {
        let src = r#"
import { NextResponse } from "next/server";
export async function GET(request: Request) {
  const userId = await requireApiUserId();
  if (!userId) return NextResponse.json({ error: "Unauthorized" }, { status: 401 });
  const vocableId = Number.parseInt(new URL(request.url).searchParams.get("vocableId") ?? "", 10);
  if (!Number.isFinite(vocableId) || vocableId < 1) {
    return NextResponse.json({ error: "Invalid vocable id" }, { status: 400 });
  }
  const decks = await getDecksWithMembershipForUser(userId, vocableId);
  return NextResponse.json({ decks });
}
export async function POST(request: Request) {
  const userId = await requireApiUserId();
  if (!userId) return NextResponse.json({ error: "Unauthorized" }, { status: 401 });
  let body: unknown;
  body = await request.json();
  const record = body && typeof body === "object" ? (body as Record<string, unknown>) : {};
  const name = typeof record.name === "string" ? record.name.trim() : "";
  const vocableId = typeof record.vocableId === "number" ? record.vocableId : Number.parseInt(String(record.vocableId ?? ""), 10);
  if (!name) return NextResponse.json({ error: "Invalid deck name" }, { status: 400 });
  if (!Number.isFinite(vocableId) || vocableId < 1) return NextResponse.json({ error: "Invalid vocable id" }, { status: 400 });
  return NextResponse.json({ deckId: "deck_1" });
}
"#;
        let alloc = Allocator::default();
        let ret = Parser::new(&alloc, src, SourceType::ts()).parse();
        assert!(ret.diagnostics.is_empty());
        let schemas = extract_nextjs_api_schemas("/api/decks", src, &ret.program);
        assert_eq!(schemas.len(), 2);

        let get_s = schemas.iter().find(|s| s.method == "GET").unwrap();
        assert!(get_s.requires_auth);
        assert_eq!(get_s.query_params.len(), 1);
        assert_eq!(get_s.query_params[0].name, "vocableId");
        assert_eq!(get_s.query_params[0].ty, "number");
        assert!(get_s.query_params[0].required);
        assert!(get_s.responses.iter().any(|r| r.status == 200 && r.fields.iter().any(|f| f.name == "decks")));
        assert!(get_s.responses.iter().any(|r| r.status == 400));
        assert!(get_s.responses.iter().any(|r| r.status == 401));

        let post_s = schemas.iter().find(|s| s.method == "POST").unwrap();
        assert!(post_s.requires_auth);
        assert!(post_s.body_fields.iter().any(|f| f.name == "name" && f.ty == "string" && f.required));
        assert!(post_s.body_fields.iter().any(|f| f.name == "vocableId" && f.ty == "number" && f.required));
        assert!(post_s.responses.iter().any(|r| r.status == 200 && r.fields.iter().any(|f| f.name == "deckId")));
    }

    #[test]
    fn runtime_warning_rules_are_runtime_scoped_and_toggleable() {
        use crate::runtimes::{resolve_runtime, RuntimeOptions};

        let tmp = std::env::temp_dir().join(format!("yanluo_rt_warn_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        std::fs::write(
            tmp.join("package.json"),
            r#"{"name":"demo","dependencies":{"next":"16.4.5","react":"19.3.1"}}"#,
        )
        .unwrap();

        // 1. Auto-detected Next.js registers the negative timestamp dev warning rule (enabled)
        let (_plugin, next_info) = resolve_runtime(&tmp, &RuntimeOptions::default());
        assert_eq!(next_info.id, "nextjs-app-router");
        let rule = next_info
            .warning_rules
            .iter()
            .find(|r| r.id == "nextjs.dev_perf_negative_timestamp")
            .expect("Next.js runtime should register dev perf warning rule");
        assert!(rule.enabled);

        // 2. Disabling module `nextjs.dev_warnings` turns the warning rule off
        let mut off_opts = RuntimeOptions::default();
        off_opts.modules.insert(MODULE_DEV_WARNINGS.to_string(), false);
        let (_plugin, next_off) = resolve_runtime(&tmp, &off_opts);
        let rule_off = next_off
            .warning_rules
            .iter()
            .find(|r| r.id == "nextjs.dev_perf_negative_timestamp")
            .unwrap();
        assert!(!rule_off.enabled);

        // 3. Switching to generic-ts registers ZERO Next.js warning rules
        let generic_opts = RuntimeOptions {
            adapter: "generic-ts".to_string(),
            modules: BTreeMap::new(),
        };
        let (_plugin, generic_info) = resolve_runtime(&tmp, &generic_opts);
        assert_eq!(generic_info.id, "generic-ts");
        assert!(generic_info.warning_rules.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
