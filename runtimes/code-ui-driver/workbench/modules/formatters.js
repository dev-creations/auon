// @ts-check

/**
 * Escapes HTML special characters for safe template interpolation.
 * @param {unknown} str
 * @returns {string}
 */
export function escapeHtml(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/**
 * Safely decodes URI components without throwing on malformed sequences.
 * @param {string} str
 * @returns {string}
 */
export function safeDecode(str) {
  try {
    return decodeURIComponent(str);
  } catch {
    return str;
  }
}

/**
 * Formats a `@step` entry into a concise human-readable label.
 * @param {import("../types.d.ts").StoryStep} step
 * @returns {string}
 */
export function formatStoryStepLabel(step) {
  if (!step) return "";
  if (step.kind === "fill") return `fill ${step.target} = "${step.value}"`;
  if (step.kind === "select") return `select ${step.target} = "${step.value}"`;
  if (step.kind === "click") return `click "${step.target}"`;
  if (step.kind === "check") return `${step.checked ? "check" : "uncheck"} "${step.target}"`;
  if (step.kind === "submit") return "submit";
  if (step.kind === "choose") return `choose ${step.effect} = ${step.outcome}`;
  if (step.kind === "set_locale") return `locale "${step.locale}"`;
  if (step.kind === "navigate") return `goto "${step.route}"`;
  if (step.kind === "wait_ms") return `wait ${step.ms}ms`;
  if (step.kind === "expect" && step.assertion) {
    const a = step.assertion;
    if (a.check === "text") return `expect ${a.negated ? "!" : ""}text("${a.text}")`;
    if (a.check === "disabled") return `expect ${a.expected ? "disabled" : "enabled"}("${a.target}")`;
    if (a.check === "visible") return `expect ${a.expected ? "visible" : "!visible"}("${a.target}")`;
    if (a.check === "route") return `expect route "${a.path}"`;
    if (a.check === "not_found") return "expect not_found (404)";
    if (a.check === "called") return `expect ${a.negated ? "!" : ""}called ${a.effect}`;
    if (a.check === "called_with") return `expect called_with ${a.effect}`;
    if (a.check === "error") return `expect ${a.expected ? "error" : "no_error"}`;
    if (a.check === "api") {
      const savePart = a.save_var && a.save_path ? ` save ${a.save_var} = response.${a.save_path}` : "";
      return `expect api ${a.method} ${a.path} -> ${a.status}${savePart}`;
    }
  }
  return step.kind;
}

/**
 * Formats a `@cleanup` step (API or UI) for UI & Docs rendering.
 * @param {import("../types.d.ts").CleanupStep} cl
 * @returns {string}
 */
export function formatCleanupStepLabel(cl) {
  if (!cl) return "";
  if (cl.kind === "api") {
    const st = cl.expected_status ? ` -> ${cl.expected_status}` : "";
    const body = cl.body_json ? ` ${cl.body_json}` : "";
    return `api ${cl.method} ${cl.path}${body}${st}`;
  }
  if (cl.kind === "ui" && cl.step) {
    return formatStoryStepLabel(cl.step);
  }
  return cl.kind || "cleanup";
}

/**
 * Determines whether an individual check item is a yellow warning.
 * @param {import("../types.d.ts").OracleCheck} c
 * @returns {boolean}
 */
export function isCheckWarning(c) {
  if (!c || !c.passed) return false;
  const lbl = String(c.label || "");
  return Boolean(
    c.warning ||
      lbl.startsWith("⚠") ||
      lbl.startsWith("Runtime-Warnung") ||
      lbl.startsWith("Keine Test-Entität")
  );
}

/**
 * Renders a single check row `<li>` with green/yellow/red styling.
 * @param {import("../types.d.ts").OracleCheck} c
 * @returns {string}
 */
export function renderCheckItemHtml(c) {
  const warn = isCheckWarning(c);
  const cls = !c.passed ? "fail" : warn ? "warn" : "pass";
  const icon = !c.passed ? "✗" : warn ? "⚠" : "✓";
  return `<li class="${cls}">${icon} <strong>${escapeHtml(c.label)}</strong>: ${escapeHtml(c.detail)}</li>`;
}
