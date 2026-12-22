pub mod rpc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

use yanluo_ir::{BlameLayer, UiExpectedEffect};

/// Unified driver protocol `yanluo-driver-v1` (for Code-UI, HTTP, Browser, Runtime, Unity).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverCapabilities {
    pub protocol_version: String,
    pub driver_name: String,
    pub active: bool,
    pub branch_control: bool,
    pub passive_trace: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchManifest {
    pub project_name: String,
    pub root_dir: String,
    pub default_route: String,
    pub stylesheets: Vec<String>,
    pub routes: Vec<RouteEntry>,
    #[serde(default)]
    pub selected_page: Option<RouteEntry>,
    #[serde(default)]
    pub components: Vec<ComponentMountEntry>,
    #[serde(default)]
    pub env_vars: BTreeMap<String, String>,
    pub effects: Vec<InterceptedEffect>,
    pub scenarios: Vec<ExecutableBranchScenario>,
    #[serde(default)]
    pub stories: Vec<yanluo_ir::UserStorySpec>,
    #[serde(default)]
    pub logic_cases: Vec<yanluo_ir::LogicCaseSpec>,
    #[serde(default)]
    pub api_routes: Vec<yanluo_ir::ApiRouteSpec>,
    #[serde(default)]
    pub http_contracts: Vec<yanluo_ir::HttpContract>,
    #[serde(default)]
    pub config: Option<yanluo_ir::YanluoProjectConfig>,
    #[serde(default)]
    pub runtime: Option<yanluo_ir::RuntimeInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteEntry {
    pub route: String,
    pub file_path: String,
    pub component_name: Option<String>,
    #[serde(default)]
    pub is_async_rsc: bool,
    #[serde(default)]
    pub dynamic_params: Vec<String>,
}

/// Directly mountable client component for real Next.js projects (when `page.tsx` is an `async` RSC).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentMountEntry {
    pub name: String,
    pub file_path: String,
    pub route: String,
    pub is_default_export: bool,
    pub props: BTreeMap<String, Value>,
    pub has_contracts: bool,
    pub inputs: Vec<String>,
    pub detected_fetches: Vec<String>,
    pub detected_members: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    #[default]
    Function,
    MemberProxy,
    Fetch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterceptedEffect {
    pub function_name: String,
    pub module_path: String,
    #[serde(default)]
    pub kind: EffectKind,
    #[serde(default)]
    pub member_path: Option<String>,
    #[serde(default)]
    pub http_method: Option<String>,
    #[serde(default)]
    pub url_pattern: Option<String>,
    pub discriminant: String,
    pub within_ms: Option<u64>,
    pub outcomes: Vec<EffectOutcomeDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectOutcomeDef {
    pub name: String,
    pub fields: Vec<EffectFieldDef>,
    pub symbolic_payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectFieldDef {
    pub name: String,
    pub ty: String,
    pub symbolic_value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutableBranchScenario {
    pub id: String,
    #[serde(default)]
    pub flow_id: String,
    pub component: String,
    pub route: String,
    pub trigger: String,
    pub outcome: String,
    pub target_effect: Option<String>,
    pub inputs: BTreeMap<String, String>,
    pub injected_outcome: Option<String>,
    pub injected_payload: Option<Value>,
    #[serde(default)]
    pub effect_overrides: BTreeMap<String, Value>,
    #[serde(default)]
    pub check_race_condition: bool,
    pub expectations: Vec<UiExpectedEffect>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverVerificationReport {
    pub driver: String,
    pub passed: bool,
    pub total_branches: usize,
    pub passed_branches: usize,
    pub failed_branches: usize,
    pub results: Vec<BranchExecutionResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchExecutionResult {
    pub scenario_id: String,
    #[serde(default)]
    pub flow_id: String,
    pub component: String,
    pub outcome: String,
    pub passed: bool,
    pub blame: Option<BlameLayer>,
    pub duration_ms: u64,
    pub observed: ObservedUiState,
    pub checks: Vec<OracleCheck>,
    pub trace: Vec<TraceEvent>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ObservedUiState {
    pub route: String,
    pub sync_submitting: bool,
    pub final_submitting: bool,
    pub error_text: Option<String>,
    #[serde(default)]
    pub body_text: Option<String>,
    pub slots: BTreeMap<String, String>,
    pub called_effects: Vec<String>,
    pub navigation_events: Vec<String>,
    pub uncaught_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleCheck {
    pub label: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceEvent {
    #[serde(default)]
    pub flow_id: Option<String>,
    #[serde(default)]
    pub at_ms: u64,
    pub phase: String,
    pub kind: String,
    pub message: String,
    pub data: Option<Value>,
}
