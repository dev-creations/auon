export interface StorageConfig {
  dir: string;
  auto_gitignore: boolean;
  logs_enabled: boolean;
  logs_dir?: string | null;
}

export interface RuntimeModuleInfo {
  id: string;
  name: string;
  description: string;
  enabled: boolean;
  stats?: string | null;
}

export interface RuntimeWarningRule {
  id: string;
  source: string;
  match_all: string[];
  label: string;
  reason: string;
  reference?: string | null;
  module_id?: string | null;
  enabled: boolean;
}

export interface RuntimeWatchConfig {
  watch_paths: string[];
  ignore_patterns: string[];
  extensions: string[];
  strategy_description: string;
}

export interface RuntimeInfo {
  id: string;
  name: string;
  version?: string | null;
  signals: string[];
  modules: RuntimeModuleInfo[];
  watch?: RuntimeWatchConfig | null;
  warning_rules?: RuntimeWarningRule[];
}

export interface EnginePluginConfig {
  id: string;
  name: string;
  kind: "yanluo-core" | "http-api" | "browser" | "external" | string;
  enabled: boolean;
  mode?: string | null;
  browsers?: string[];
  base_url?: string | null;
  scope?: string | null;
  include_stories?: boolean | null;
  concurrency?: number | null;
  route_params?: Record<string, string>;
  exclude_routes?: string[];
  description?: string | null;
}

export interface AuthPluginConfig {
  plugin: string;
  enabled: boolean;
  base_url: string;
  sign_in_path: string;
  session_path: string;
  sign_out_path: string;
  header_name?: string | null;
}

export interface AccountConfig {
  id: string;
  label: string;
  role: string;
  auth: string;
  email_env?: string | null;
  password_env?: string | null;
  token_env?: string | null;
  enabled: boolean;
  include_routes?: string[];
  exclude_routes?: string[];
}

export interface HooksConfig {
  before_suite?: string | null;
  after_suite?: string | null;
  before_story?: string | null;
  after_story?: string | null;
  timeout_ms?: number | null;
}

export interface YanluoProjectConfig {
  schema_version: number;
  storage: StorageConfig;
  hooks?: HooksConfig | null;
  plugins: {
    runtime: {
      adapter: string;
      modules: Record<string, boolean>;
    };
    engines: EnginePluginConfig[];
    auth: AuthPluginConfig;
  };
  accounts: AccountConfig[];
}

export interface BrowserAdapterInfo {
  id: "chromium" | "firefox" | "webkit" | string;
  name: string;
  engine: string;
  available: boolean;
  executable_path?: string | null;
  supports_screencast: boolean;
  install_hint: string;
}

export interface StoryAssertion {
  check: string;
  text?: string;
  negated?: boolean;
  target?: string;
  expected?: boolean;
  path?: string;
  effect?: string;
  method?: string;
  status?: number;
  save_var?: string | null;
  save_path?: string | null;
}

export interface StoryStep {
  kind: string;
  target?: string;
  value?: string;
  checked?: boolean;
  effect?: string;
  outcome?: string;
  locale?: string;
  route?: string;
  ms?: number;
  method?: string;
  path?: string;
  status?: number;
  body_json?: string | null;
  network_error?: string | boolean | null;
  raw?: string;
  step?: StoryStep;
  assertion?: StoryAssertion;
}

export interface CleanupStep {
  kind: "api" | "ui";
  method?: string;
  path?: string;
  body_json?: string | null;
  expected_status?: number | null;
  step?: StoryStep;
}

export interface UserStorySpec {
  id: string;
  title: string;
  feature: string;
  description?: string | null;
  target_kind: string;
  target: string;
  target_file?: string | null;
  role?: string | null;
  steps: StoryStep[];
  cleanup?: CleanupStep[];
  location?: { file: string; line: number };
}

export interface OracleCheck {
  label: string;
  passed: boolean;
  detail: string;
  warning?: boolean;
}

export interface BranchExecutionResult {
  scenario_id: string;
  flow_id?: string;
  component: string;
  outcome: string;
  passed: boolean;
  blame?: string | null;
  duration_ms: number;
  trace_file?: string | null;
  trace_url?: string | null;
  observed?: {
    route?: string;
    error_text?: string | null;
    body_text?: string | null;
    uncaught_error?: string | null;
  };
  checks: OracleCheck[];
  trace?: Array<{ data?: Record<string, any> }>;
}

export interface LogicCaseSpec {
  function_name: string;
  module_path: string;
  case_name: string;
  args_json: string;
  expected_json?: string | null;
  expected_throws?: string | null;
  location?: { file: string; line: number; col?: number };
}

export interface PhaseProgress {
  done: number;
  total: number;
  passed: number;
  failed: number;
  status: string;
}

export interface VerifyJobState {
  running: boolean;
  finished?: boolean;
  job_id?: number;
  started_at_ms?: number;
  elapsed_ms?: number;
  phase?: string;
  done_checks?: number;
  total_checks?: number;
  passed_checks?: number;
  failed_checks?: number;
  phases?: Record<string, PhaseProgress>;
  error?: string | null;
}

export interface BrowserLiveJob {
  job_id: string;
  running: boolean;
  finished: boolean;
  phase: string;
  url: string;
  browser: string;
  started_at_ms: number;
  elapsed_ms: number;
  live_frame_url?: string | null;
  frame_seq: number;
  pending_count: number;
  total_requests: number;
  network_requests: Array<Record<string, any>>;
  console_logs: Array<Record<string, any>>;
  trace_file?: string | null;
  trace_url?: string | null;
  result?: Record<string, any> | null;
  error?: string | null;
}

export interface WatchEvent {
  at_ms: number;
  file: string;
  rule: string;
  engine_filter: string;
  reason: string;
}

export interface WatchState {
  enabled: boolean;
  runtime_id?: string;
  runtime_name?: string;
  watched_files?: number;
  last_change_at_ms?: number | null;
  trigger_count?: number;
  events?: WatchEvent[];
}

export interface DriverVerificationReport {
  driver: string;
  passed: boolean;
  total_branches: number;
  passed_branches: number;
  failed_branches: number;
  results: BranchExecutionResult[];
}

export interface CoverageReport {
  overall_percent: number;
  high_gap_count: number;
  medium_gap_count: number;
  low_gap_count: number;
  dimensions: Array<{ label: string; percent: number; detail: string }>;
}

export interface ApiRouteSpec {
  route: string;
  file_path: string;
  methods: string[];
  requires_auth: boolean;
  method_schemas?: Array<{
    method: string;
    path_params?: Array<{ name: string; ty: string }>;
    query_params?: Array<{ name: string; ty: string }>;
    body_fields?: Array<{ name: string; ty: string }>;
  }>;
}

export interface HttpCaseSpec {
  name: string;
  expected_status: number;
  request_body?: string | null;
  request_content_type?: string | null;
  expected_body_contains?: string[];
  expected_json_fields?: string[];
  fields?: string[];
}

export interface HttpContract {
  name: string;
  method: string;
  path: string;
  doc?: string | null;
  within_ms?: number | null;
  cases: HttpCaseSpec[];
  location?: { file: string; line: number; col?: number };
}

export interface VerificationDepthSummary {
  flowsSpec: number;
  pagesSpec: number;
  pagesSmoke: number;
  apisSpec: number;
  apisSmoke: number;
  logicSpec: number;
  componentsSpec: number;
  specTotal: number;
  autoSmokeTotal: number;
  coveredRoutes: number;
  smokeOnlyRoutes: number;
}

export interface TraceInfo {
  traceFile: string | null;
  traceUrl: string | null;
}

export interface FullCheckResult {
  spec: {
    project_name: string;
    runtime?: RuntimeInfo | null;
    stories: UserStorySpec[];
    api_routes: ApiRouteSpec[];
    http_contracts?: HttpContract[];
    logic_cases: LogicCaseSpec[];
    ui_components: Array<{ name: string; actions?: unknown[] }>;
    pages: Array<{ route: string; file_path: string }>;
  };
  manifest: {
    scenarios?: unknown[];
  };
  config: YanluoProjectConfig;
  logic_report?: DriverVerificationReport | null;
  api_report?: DriverVerificationReport | null;
  http_report?: DriverVerificationReport | null;
  story_report?: DriverVerificationReport | null;
  driver_report?: DriverVerificationReport | null;
  browser_report?: DriverVerificationReport | null;
  coverage?: CoverageReport | null;
  overall_passed: boolean;
}
