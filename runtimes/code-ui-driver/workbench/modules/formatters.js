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
  if (checks.some((c) => c && (c.warning || String(c.name || "").toLowerCase().includes("warning")))) {
    return "warn";
  }
  return "pass";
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
