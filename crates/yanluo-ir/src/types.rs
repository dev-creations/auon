use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::diagnostics::SourceLocation;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectSpec {
    pub project_name: String,
    pub root_dir: String,
    pub types: BTreeMap<String, TypeDef>,
    pub states: Vec<StateContract>,
    pub functions: Vec<FunctionContract>,
    pub ui_components: Vec<UiComponentSpec>,
    pub pages: Vec<PageRoute>,
    pub stylesheets: Vec<String>,
    #[serde(default)]
    pub api_routes: Vec<ApiRouteSpec>,
    #[serde(default)]
    pub http_contracts: Vec<HttpContract>,
    #[serde(default)]
    pub env_vars: Vec<EnvVarSpec>,
    #[serde(default)]
    pub stories: Vec<UserStorySpec>,
    #[serde(default)]
    pub logic_cases: Vec<LogicCaseSpec>,
    #[serde(default)]
    pub runtime: Option<RuntimeInfo>,
    #[serde(default)]
    pub skipped_files: Vec<SkippedFile>,
}

/// Automatically detected project runtime (e.g. Next.js App Router) including loaded runtime modules.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeInfo {
    /// e.g. `"nextjs-app-router"` | `"react-vite"` | `"generic-ts"`
    pub id: String,
    /// e.g. `"Next.js (App Router)"`
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub signals: Vec<String>,
    #[serde(default)]
    pub modules: Vec<RuntimeModuleInfo>,
    #[serde(default)]
    pub watch: Option<RuntimeWatchConfig>,
    #[serde(default)]
    pub warning_rules: Vec<RuntimeWarningRule>,
}

fn default_true_flag() -> bool {
    true
}

/// Modular runtime warning rule: each runtime (e.g. Next.js, Vite, Remix) can register known
/// framework/dev-mode errors that are treated as `⚠ WARN` instead of a hard app error for that runtime.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeWarningRule {
    pub id: String,
    /// Source: `"pageerror"` | `"console_error"` | `"any"`
    pub source: String,
    /// All substrings must appear (case-insensitively) in the error message
    pub match_all: Vec<String>,
    /// Short title for the check line
    pub label: String,
    /// Explanation of why this runtime classifies the error as a warning
    pub reason: String,
    /// Optional upstream issue reference (e.g. `"vercel/next.js#99032"`)
    #[serde(default)]
    pub reference: Option<String>,
    /// Optional runtime module that controls enabling/disabling this rule
    #[serde(default)]
    pub module_id: Option<String>,
    #[serde(default = "default_true_flag")]
    pub enabled: bool,
}

/// Runtime-dependent watch configuration (which directories are watched and which build artifacts are ignored).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeWatchConfig {
    #[serde(default)]
    pub watch_paths: Vec<String>,
    #[serde(default)]
    pub ignore_patterns: Vec<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub strategy_description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CoverageDimension {
    pub id: String,
    pub label: String,
    pub covered: usize,
    pub total: usize,
    pub percent: u8,
    pub verified_passed: usize,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DomainCoverageRow {
    pub domain: String,
    pub pages_covered: usize,
    pub pages_total: usize,
    pub apis_covered: usize,
    pub apis_total: usize,
    pub interactive_covered: usize,
    pub interactive_total: usize,
    pub stories_count: usize,
    pub overall_percent: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CoverageGap {
    /// `"high"` | `"medium"` | `"low"`
    pub priority: String,
    /// `"api"` | `"component"` | `"page"` | `"logic"` | `"browser"`
    pub category: String,
    pub domain: String,
    pub title: String,
    pub path: String,
    pub reason: String,
    pub recommendation: String,
    /// Optional target metadata so UI can jump straight to Sandbox / API-Inspector / Chromium
    #[serde(default)]
    pub action_kind: Option<String>,
    #[serde(default)]
    pub action_target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CoverageReport {
    pub overall_percent: u8,
    pub dimensions: Vec<CoverageDimension>,
    pub domains: Vec<DomainCoverageRow>,
    pub gaps: Vec<CoverageGap>,
    pub high_gap_count: usize,
    pub medium_gap_count: usize,
    pub low_gap_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeModuleInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    #[serde(default)]
    pub stats: Option<String>,
}

/// Executable business logic contract (`@case`) for pure domain functions (e.g. `lib/**`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LogicCaseSpec {
    pub function_name: String,
    pub module_path: String,
    pub case_name: String,
    pub args_json: String,
    pub expected_json: Option<String>,
    pub expected_throws: Option<String>,
    pub location: SourceLocation,
}

/// Multi-step end-to-end user story (`@story`) with steps, `.env` preconditions, assertions & automatic `@cleanup`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserStorySpec {
    pub id: String,
    pub title: String,
    pub feature: String,
    pub description: Option<String>,
    /// `"component"` or `"page"`
    pub target_kind: String,
    /// Component name (e.g. `PlanSelector`) or page route (e.g. `/[lang]/pricing`)
    pub target: String,
    #[serde(default)]
    pub target_file: Option<String>,
    /// Explicit test role for real browser execution (`@as guest | user | admin`)
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub env_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub props_json: Option<String>,
    pub steps: Vec<StoryStep>,
    /// Automatic cleanup steps (`@cleanup`) guaranteed to run in the browser runner's `finally` block.
    #[serde(default)]
    pub cleanup: Vec<CleanupStep>,
    pub location: SourceLocation,
}

/// Cleanup step of a mutating user story (`@cleanup`), guaranteed to run in the `finally` block.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CleanupStep {
    /// Authenticated HTTP cleanup request over the same browser session (`@cleanup api DELETE /api/decks/{{deckId}}`)
    Api {
        method: String,
        path: String,
        #[serde(default)]
        body_json: Option<String>,
        #[serde(default)]
        expected_status: Option<u16>,
    },
    /// UI-based cleanup step in the browser (`@cleanup goto "/en/decks"`, `@cleanup click "deck-delete-{{deckId}}"`)
    Ui { step: StoryStep },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StoryStep {
    Fill { target: String, value: String },
    Click { target: String },
    Check { target: String, checked: bool },
    Select { target: String, value: String },
    Submit,
    Choose { effect: String, outcome: String },
    SetLocale { locale: String },
    Navigate { route: String },
    WaitMs { ms: u64 },
    /// Intercepts matching API calls in the browser without writing JS (`@step mock api POST /api/checkout -> 500 { error: "declined" }` or `-> timeout`)
    MockApi {
        method: String,
        path: String,
        status: u16,
        #[serde(default)]
        body_json: Option<String>,
        #[serde(default)]
        network_error: Option<String>,
    },
    Expect { assertion: StoryAssertion },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "check", rename_all = "snake_case")]
pub enum StoryAssertion {
    Text { text: String, negated: bool },
    Disabled { target: String, expected: bool },
    Visible { target: String, expected: bool },
    Route { path: String },
    NotFound,
    Called { effect: String, negated: bool },
    CalledWith { effect: String, subset_json: String },
    Error { expected: bool },
    /// Real network request in the browser (`@step expect api POST /api/decks -> 200 save deckId = response.deckId`)
    Api {
        method: String,
        path: String,
        status: u16,
        #[serde(default)]
        save_var: Option<String>,
        #[serde(default)]
        save_path: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvVarSpec {
    pub name: String,
    pub is_public: bool,
    pub is_feature_flag: bool,
    pub is_secret: bool,
    pub default_value: Option<String>,
    pub used_in: Vec<String>,
}

impl ProjectSpec {
    pub fn find_function(&self, name: &str) -> Option<&FunctionContract> {
        self.functions.iter().find(|f| {
            f.name == name
                || f.member_target.as_deref() == Some(name)
        })
    }

    pub fn find_type(&self, name: &str) -> Option<&TypeDef> {
        self.types.get(name)
    }

    pub fn find_api_route(&self, path: &str) -> Option<&ApiRouteSpec> {
        self.api_routes
            .iter()
            .filter(|r| routes_match(&r.route, path))
            .max_by_key(|r| route_specificity(&r.route, path))
    }

    pub fn has_matching_page(&self, target_path: &str) -> bool {
        self.pages.iter().any(|p| routes_match(&p.route, target_path))
    }
}

/// Matches a Next.js route (including dynamic segments like `/[lang]/dashboard` or `[...slug]`)
/// against a concrete or parameterized target route (e.g. `/en/dashboard` or `/{lang}/dashboard`).
pub fn routes_match(pattern: &str, candidate: &str) -> bool {
    let p_clean = pattern.split('?').next().unwrap_or(pattern).trim_end_matches('/');
    let c_clean = candidate.split('?').next().unwrap_or(candidate).trim_end_matches('/');
    let p_norm = if p_clean.is_empty() { "/" } else { p_clean };
    let c_norm = if c_clean.is_empty() { "/" } else { c_clean };

    if p_norm == c_norm {
        return true;
    }

    let p_segs: Vec<&str> = p_norm.trim_start_matches('/').split('/').filter(|s| !s.is_empty()).collect();
    let c_segs: Vec<&str> = c_norm.trim_start_matches('/').split('/').filter(|s| !s.is_empty()).collect();

    let mut pi = 0;
    let mut ci = 0;
    while pi < p_segs.len() && ci < c_segs.len() {
        let ps = p_segs[pi];
        let cs = c_segs[ci];
        if (ps.starts_with("[...") && ps.ends_with(']')) || (ps.starts_with("[[...") && ps.ends_with("]]")) {
            return true;
        }
        if (ps.starts_with('[') && ps.ends_with(']'))
            || (ps.starts_with('{') && ps.ends_with('}'))
            || (ps.starts_with('<') && ps.ends_with('>'))
            || (ps.starts_with(':') && ps.len() > 1)
            || (cs.starts_with('[') && cs.ends_with(']'))
            || (cs.starts_with('{') && cs.ends_with('}'))
            || (cs.starts_with('<') && cs.ends_with('>'))
            || (cs.starts_with(':') && cs.len() > 1)
            || ps == "*"
            || cs == "*"
        {
            pi += 1;
            ci += 1;
            continue;
        }
        if ps != cs {
            return false;
        }
        pi += 1;
        ci += 1;
    }

    if pi < p_segs.len() && p_segs[pi].starts_with("[[...") && p_segs[pi].ends_with("]]") {
        return true;
    }
    pi == p_segs.len() && ci == c_segs.len()
}

fn is_catch_all_segment(seg: &str) -> bool {
    (seg.starts_with("[...") && seg.ends_with(']'))
        || (seg.starts_with("[[...") && seg.ends_with("]]"))
}

fn is_dynamic_segment(seg: &str) -> bool {
    is_catch_all_segment(seg)
        || (seg.starts_with('[') && seg.ends_with(']'))
        || (seg.starts_with('{') && seg.ends_with('}'))
        || (seg.starts_with('<') && seg.ends_with('>'))
        || (seg.starts_with(':') && seg.len() > 1)
        || seg == "*"
}

fn route_specificity(pattern: &str, candidate: &str) -> (bool, bool, usize, usize) {
    let p_clean = pattern.split('?').next().unwrap_or(pattern).trim_end_matches('/');
    let c_clean = candidate.split('?').next().unwrap_or(candidate).trim_end_matches('/');
    let p_norm = if p_clean.is_empty() { "/" } else { p_clean };
    let c_norm = if c_clean.is_empty() { "/" } else { c_clean };

    let exact_match = p_norm == c_norm;
    let p_segs: Vec<&str> = p_norm.trim_start_matches('/').split('/').filter(|s| !s.is_empty()).collect();
    let c_segs: Vec<&str> = c_norm.trim_start_matches('/').split('/').filter(|s| !s.is_empty()).collect();

    let no_catch_all = !p_segs.iter().any(|s| is_catch_all_segment(s));
    let static_segments = p_segs.iter().filter(|s| !is_dynamic_segment(s)).count();
    let exact_static_matches = p_segs
        .iter()
        .zip(c_segs.iter())
        .filter(|(ps, cs)| !is_dynamic_segment(ps) && ps == cs)
        .count();

    (exact_match, no_catch_all, exact_static_matches, static_segments)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkippedFile {
    pub file: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TypeDef {
    pub name: String,
    pub kind: TypeKind,
    pub location: Option<SourceLocation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "tag", rename_all = "snake_case")]
pub enum TypeKind {
    DiscriminatedUnion {
        discriminant: String,
        variants: Vec<UnionVariant>,
    },
    StringUnion {
        values: Vec<String>,
    },
    Interface {
        fields: Vec<FieldDef>,
    },
    Alias {
        target: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnionVariant {
    pub name: String,
    pub fields: Vec<FieldDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FieldDef {
    pub name: String,
    pub ty: String,
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StateContract {
    pub name: String,
    pub doc: Option<String>,
    pub fields: Vec<FieldDef>,
    pub invariants: Vec<InvariantRule>,
    pub location: SourceLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InvariantRule {
    pub kind: InvariantKind,
    pub expression: String,
    pub within_ms: Option<u64>,
    pub location: SourceLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InvariantKind {
    Always,
    Eventually,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FunctionContract {
    pub name: String,
    pub doc: Option<String>,
    pub module_path: String,
    pub is_async: bool,
    pub is_stub: bool,
    #[serde(default)]
    pub is_server_action: bool,
    #[serde(default)]
    pub is_default_export: bool,
    /// Optional target for proxy/member/fetch contracts, e.g. `authClient.signIn.email` or `POST /api/newsletter`
    #[serde(default)]
    pub member_target: Option<String>,
    pub params: Vec<ParamSpec>,
    pub return_type: Option<String>,
    pub throws: Vec<ThrowSpec>,
    pub returns: Option<ReturnContract>,
    pub assumes: Vec<String>,
    pub location: SourceLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParamSpec {
    pub name: String,
    pub ts_type: String,
    pub constraint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThrowSpec {
    pub error_type: Option<String>,
    pub condition: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReturnContract {
    pub is_async: bool,
    pub within_ms: Option<u64>,
    pub outcomes: Vec<OutcomeSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OutcomeSpec {
    pub name: String,
    pub fields: Vec<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiComponentSpec {
    pub name: String,
    pub doc: Option<String>,
    pub module_path: String,
    pub is_client: bool,
    pub is_stub: bool,
    #[serde(default)]
    pub is_default_export: bool,
    #[serde(default)]
    pub is_exported: bool,
    #[serde(default)]
    pub props: Vec<FieldDef>,
    pub actions: Vec<UiActionContract>,
    pub extracted_ui: ExtractedUiMap,
    pub location: SourceLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiActionContract {
    pub trigger: String,
    pub target_function: Option<String>,
    pub branches: Vec<UiBranchExpectation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiBranchExpectation {
    pub outcome: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub with_effects: BTreeMap<String, String>,
    pub effects: Vec<UiExpectedEffect>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiExpectedEffect {
    Route { path: String },
    ShowSlot { slot: String, contains_field: Option<String> },
    HideSlot { slot: String },
    ShowText { text: String },
    NotCalled { function: String },
    Called { function: String },
    Raw { expression: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtractedUiMap {
    pub inputs: Vec<UiInputField>,
    pub triggers: Vec<UiTriggerElement>,
    pub alert_slots: Vec<String>,
    pub called_functions: Vec<String>,
    pub handled_outcomes: Vec<String>,
    pub router_targets: Vec<String>,
    pub uses_router: bool,
    pub has_try_catch: bool,
    pub has_finally_reset: bool,
    #[serde(default)]
    pub fetch_calls: Vec<DetectedFetchCall>,
    #[serde(default)]
    pub member_calls: Vec<String>,
    #[serde(default)]
    pub imported_modules: Vec<ImportedSymbol>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct DetectedFetchCall {
    pub url: String,
    pub method: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImportedSymbol {
    pub local_name: String,
    pub imported_name: String,
    pub source: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiInputField {
    pub name: String,
    pub input_type: String,
    pub required: bool,
    pub min_length: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiTriggerElement {
    pub element: String,
    pub event: String,
    pub handler: Option<String>,
    pub button_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PageRoute {
    pub route: String,
    pub file_path: String,
    pub component_name: Option<String>,
    pub imported_components: Vec<String>,
    #[serde(default)]
    pub dynamic_imports: Vec<String>,
    #[serde(default)]
    pub dynamic_params: Vec<String>,
    #[serde(default)]
    pub is_async_rsc: bool,
    #[serde(default)]
    pub is_client: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiParamSchema {
    pub name: String,
    /// `"string"` | `"number"` | `"boolean"` | `"array"` | `"object"`
    pub ty: String,
    pub required: bool,
    #[serde(default)]
    pub example: Option<String>,
    /// Source: `"segment"` | `"searchParams"` | `"request.json"` | `"zod"`
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiResponseSchema {
    pub status: u16,
    #[serde(default)]
    pub fields: Vec<FieldDef>,
    #[serde(default)]
    pub error_example: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiMethodSchema {
    pub method: String,
    #[serde(default)]
    pub requires_auth: bool,
    #[serde(default)]
    pub path_params: Vec<ApiParamSchema>,
    #[serde(default)]
    pub query_params: Vec<ApiParamSchema>,
    #[serde(default)]
    pub body_fields: Vec<ApiParamSchema>,
    #[serde(default)]
    pub responses: Vec<ApiResponseSchema>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiRouteSpec {
    pub route: String,
    pub file_path: String,
    pub methods: Vec<String>,
    pub observed_statuses: Vec<u16>,
    pub observed_error_codes: Vec<String>,
    #[serde(default)]
    pub observed_json_keys: Vec<String>,
    #[serde(default)]
    pub requires_auth: bool,
    #[serde(default)]
    pub has_rate_limit: bool,
    #[serde(default)]
    pub uses_validation: bool,
    #[serde(default)]
    pub method_schemas: Vec<ApiMethodSchema>,
    pub location: SourceLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HttpContract {
    pub name: String,
    pub method: String,
    pub path: String,
    pub doc: Option<String>,
    pub within_ms: Option<u64>,
    pub cases: Vec<HttpCaseSpec>,
    pub location: SourceLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HttpCaseSpec {
    pub name: String,
    pub expected_status: u16,
    pub request_body: Option<String>,
    pub request_content_type: Option<String>,
    pub expected_body_contains: Vec<String>,
    pub expected_json_fields: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_route(route: &str, methods: &[&str]) -> ApiRouteSpec {
        ApiRouteSpec {
            route: route.to_string(),
            file_path: "internal/api/server.go".to_string(),
            methods: methods.iter().map(|m| (*m).to_string()).collect(),
            observed_statuses: vec![],
            observed_error_codes: vec![],
            observed_json_keys: vec![],
            requires_auth: true,
            has_rate_limit: false,
            uses_validation: false,
            method_schemas: vec![],
            location: SourceLocation {
                file: "internal/api/server.go".to_string(),
                line: 1,
                col: 1,
            },
        }
    }

    #[test]
    fn find_api_route_prefers_static_sibling_over_dynamic_param() {
        let mut spec = ProjectSpec {
            project_name: "test".to_string(),
            root_dir: ".".to_string(),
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
        // Dynamic `[secretId]` intentionally comes first (same ASCII order as BTreeMap: '[' < 'i').
        spec.api_routes.push(mk_route("/api/v1/projects/[projectId]/secrets/[secretId]", &["DELETE"]));
        spec.api_routes.push(mk_route("/api/v1/projects/[projectId]/secrets/import", &["POST"]));
        spec.api_routes.push(mk_route("/api/v1/projects/[projectId]/[...rest]", &["GET"]));

        let by_contract = spec
            .find_api_route("/api/v1/projects/[projectId]/secrets/import")
            .expect("expected static import route");
        assert_eq!(by_contract.route, "/api/v1/projects/[projectId]/secrets/import");
        assert_eq!(by_contract.methods, vec!["POST"]);

        let by_concrete = spec
            .find_api_route("/api/v1/projects/proj_1/secrets/import")
            .expect("expected static import route for concrete path");
        assert_eq!(by_concrete.route, "/api/v1/projects/[projectId]/secrets/import");

        let by_dynamic = spec
            .find_api_route("/api/v1/projects/proj_1/secrets/sec_42")
            .expect("expected dynamic secretId route");
        assert_eq!(by_dynamic.route, "/api/v1/projects/[projectId]/secrets/[secretId]");
    }
}
