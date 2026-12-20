// @ts-check

/**
 * Escapes HTML special characters for safe interpolation.
 * @param {any} value
 * @returns {string}
 */
export function esc(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/**
 * Formats millisecond durations compactly for human reading.
 * @param {number | null | undefined} ms
 * @returns {string}
 */
export function formatMs(ms) {
  if (ms === null || ms === undefined || Number.isNaN(Number(ms))) return "—";
  const n = Number(ms);
  if (n < 1000) return `${Math.round(n)}ms`;
  return `${(n / 1000).toFixed(1)}s`;
}

/**
 * Formats an epoch timestamp (ms) into a concise local time string.
 * @param {number | null | undefined} epochMs
 * @returns {string}
 */
export function formatTimestamp(epochMs) {
  if (!epochMs) return "Never";
  const d = new Date(Number(epochMs));
  if (Number.isNaN(d.getTime())) return "—";
  const now = Date.now();
  const diffSec = Math.round((now - d.getTime()) / 1000);
  if (diffSec < 60 && diffSec >= 0) return "Just now";
  if (diffSec < 3600 && diffSec >= 0) return `${Math.floor(diffSec / 60)}m ago`;
  return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) +
    " · " +
    d.toLocaleDateString([], { month: "short", day: "numeric" });
}

/**
 * Renders a `@story` step object into clean plain-English copy for humans.
 * @param {any} step
 * @returns {string}
 */
export function formatStepHuman(step) {
  if (!step || typeof step !== "object") return String(step || "");
  const kind = step.kind || "";
  if (kind === "navigate" || kind === "goto") return `Open ${step.route || "/"}`;
  if (kind === "set_locale" || kind === "locale") return `Switch language to "${step.locale || "en"}"`;
  if (kind === "fill") return `Type "${step.value ?? ""}" into ${step.target || "input"}`;
  if (kind === "select") return `Select "${step.value ?? ""}" in ${step.target || "menu"}`;
  if (kind === "click") return `Click "${step.target || "element"}"`;
  if (kind === "check") return step.checked === false ? `Uncheck "${step.target || "checkbox"}"` : `Check "${step.target || "checkbox"}"`;
  if (kind === "uncheck") return `Uncheck "${step.target || "checkbox"}"`;
  if (kind === "submit") return "Submit form";
  if (kind === "wait_ms") return `Wait ${step.ms || 0}ms`;
  if (kind === "api" || kind === "api_call") {
    const exp = step.expected_status ? ` → ${step.expected_status}` : "";
    return `Call ${step.method || "DELETE"} ${step.path || "/"}${exp}`;
  }
  if (kind === "ui" && step.step) return formatStepHuman(step.step);
  if (kind === "expect" && step.assertion) {
    const a = step.assertion;
    if (a.check === "visible") {
      const hidden = a.expected === false || a.negated === true;
      return hidden ? `Verify "${a.target}" is hidden` : `Verify "${a.target}" is visible`;
    }
    if (a.check === "text") return a.negated ? `Verify text "${a.text}" is absent` : `Verify page contains "${a.text}"`;
    if (a.check === "route") return `Verify route matches ${a.path}`;
    if (a.check === "disabled") return a.expected ? `Verify "${a.target}" is disabled` : `Verify "${a.target}" is enabled`;
    if (a.check === "not_found") return "Verify 404 Not Found page";
    if (a.check === "error") return a.expected ? "Verify error state is shown" : "Verify no error state";
    if (a.check === "called") return a.negated ? `Verify ${a.effect} is not called` : `Verify ${a.effect} is called`;
    if (a.check === "api") {
      const save = a.save_var ? ` (capture ${a.save_var})` : "";
      return `Verify API ${a.method || "GET"} ${a.path || "/"} returns ${a.status || 200}${save}`;
    }
  }
  if (kind === "choose" || kind === "choose_branch") return `Simulate ${step.effect} → ${step.outcome}`;
  return step.raw || kind || "Step";
}

/**
 * Classifies a browser check list as pass / warn / fail.
 * @param {any} item
 * @returns {"pass" | "warn" | "fail"}
 */
export function classifyBrowserItem(item) {
  if (!item) return "pass";
  if (item.passed === false) return "fail";
  const checks = Array.isArray(item.checks) ? item.checks : [];
  if (checks.some((c) => c && c.passed === false)) return "fail";
  if (
    item.warning === true ||
    checks.some((c) => c && (c.warning || String(c.label || c.name || "").toLowerCase().includes("warning")))
  ) {
    return "warn";
  }
  return "pass";
}

/**
 * Normalizes a single `BranchExecutionResult` (from Rust `DriverVerificationReport.results`)
 * into a flat UI-friendly browser Story or Page record.
 * @param {any} r
 */
function normalizeBrowserBranchResult(r) {
  const meta = (Array.isArray(r?.trace) && r.trace[0]?.data) ? r.trace[0].data : {};
  const scenarioId = String(r?.scenario_id || "");
  const isStory = meta.kind === "story" || scenarioId.startsWith("browser_story::");
  const rawStoryId =
    meta.story_id ||
    r?.flow_id ||
    (isStory ? scenarioId.replace(/^browser_story::/, "").split("::")[0] : "");
  const checks = Array.isArray(r?.checks)
    ? r.checks.map((c) => ({
        ...c,
        label: c?.label || c?.name || "Check",
        name: c?.name || c?.label || "Check",
      }))
    : [];
  const screenshotFile = meta.screenshot_file || r?.screenshot || null;
  const screenshotUrl =
    meta.screenshot_url ||
    r?.screenshot_url ||
    (screenshotFile ? `/api/browser-screenshot/${encodeURIComponent(screenshotFile)}` : null);
  const routePattern = meta.route_pattern || meta.resolved_url || r?.observed?.route || r?.component || "/";
  const concreteRoute = meta.resolved_url || meta.route_pattern || r?.component || "/";

  return {
    isStory,
    id: rawStoryId,
    story_id: rawStoryId,
    route_pattern: routePattern,
    route: concreteRoute,
    title: String(r?.component || "").replace(/^▶\s*/, "") || rawStoryId || routePattern,
    passed: r?.passed !== false,
    warning: Boolean(meta.warning),
    duration_ms: r?.duration_ms ?? 0,
    http_status: meta.status ?? r?.status ?? null,
    status: meta.status ?? r?.status ?? null,
    error: r?.observed?.error_text || r?.observed?.uncaught_error || r?.error || null,
    screenshot: screenshotFile,
    screenshot_url: screenshotUrl,
    console_logs: Array.isArray(meta.console_logs) ? meta.console_logs : [],
    network_requests: Array.isArray(meta.network_requests) ? meta.network_requests : [],
    browser: meta.browser || null,
    account_id: meta.account_id || null,
    final_url: meta.final_url || meta.url || null,
    checks,
  };
}

/**
 * Extracts normalized browser Story and Page result items from `state.browser_report`.
 * Works with Rust's canonical `browser_report.results` as well as legacy `.stories`/`.pages`.
 * Deduplicates multi-browser/multi-account runs per story ID or route pattern (failures take precedence).
 * @param {any} state
 * @returns {{ stories: any[], pages: any[] }}
 */
export function extractBrowserResults(state) {
  const br = state?.browser_report;
  /** @type {Map<string, any>} */
  const storyMap = new Map();
  /** @type {Map<string, any>} */
  const pageMap = new Map();

  const upsert = (map, key, item) => {
    if (!key) return;
    const prev = map.get(key);
    if (!prev || item.passed === false || (prev.passed !== false && item.warning)) {
      map.set(key, item);
    }
  };

  if (Array.isArray(br?.results)) {
    for (const r of br.results) {
      const norm = normalizeBrowserBranchResult(r);
      if (norm.isStory) {
        upsert(storyMap, norm.id || norm.title, norm);
      } else {
        upsert(pageMap, norm.route_pattern || norm.route, norm);
      }
    }
  }
  if (Array.isArray(br?.stories)) {
    for (const s of br.stories) {
      const id = s?.id || s?.story_id || "";
      if (id && !storyMap.has(id)) storyMap.set(id, s);
    }
  }
  if (Array.isArray(br?.pages)) {
    for (const p of br.pages) {
      const key = p?.route_pattern || p?.route || "";
      if (key && !pageMap.has(key)) pageMap.set(key, p);
    }
  }

  return {
    stories: Array.from(storyMap.values()),
    pages: Array.from(pageMap.values()),
  };
}

/**
 * Extracts combined API verification results from `state.api_report` and `state.http_report`.
 * @param {any} state
 * @returns {any[]}
 */
export function extractApiResults(state) {
  const combined = [
    ...(Array.isArray(state?.api_report?.results) ? state.api_report.results : []),
    ...(Array.isArray(state?.http_report?.results) ? state.http_report.results : []),
  ];
  /** @type {Map<string, any>} */
  const byId = new Map();
  for (const r of combined) {
    const key = String(r?.scenario_id || `${r?.component || ""}::${r?.outcome || ""}`);
    const prev = byId.get(key);
    if (!prev || r?.passed === false) byId.set(key, r);
  }
  return Array.from(byId.values());
}

/**
 * Extracts UI component sandbox results from `state.driver_report`.
 * @param {any} state
 * @returns {any[]}
 */
export function extractUiResults(state) {
  if (Array.isArray(state?.driver_report?.results)) return state.driver_report.results;
  if (Array.isArray(state?.driver_report?.checks)) return state.driver_report.checks;
  return [];
}

/**
 * Resolves a route pattern (e.g. `/[lang]/decks/[id]`) using configured route_params.
 * @param {string} route
 * @param {Record<string, string>} [params]
 * @returns {string}
 */
export function resolveRoutePath(route, params = {}) {
  return String(route || "/").replace(/\[([^\]]+)\]/g, (_, name) => {
    if (params && params[name]) return params[name];
    if (name === "lang" || name === "locale") return "en";
    if (name === "slug") return "sample";
    return "1";
  });
}
