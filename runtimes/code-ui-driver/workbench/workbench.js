// @ts-check
import {
  fetchState,
  fetchConfigBundle,
  postYanluoConfig,
  fetchBrowserEngines,
  fetchLatestAgentLogs,
  fetchHistory,
  fetchCoverage,
  fetchWatchStatus,
  toggleWatch,
  startVerify,
  fetchVerifyStatus,
  startBrowserRun,
  fetchBrowserRunStatus,
  invokeApiRoute,
  reanalyzeProject,
  saveSnapshot,
  selectSandboxComponent,
  testAccountLogin,
} from "./modules/api.js";
import {
  esc,
  classifyBrowserItem,
  resolveRoutePath,
  isParameterizedRoute,
  findMatchingPage,
  extractBrowserResults,
  extractApiResults,
  getStoriesForPage,
  getHttpContractsForRoute,
} from "./modules/formatters.js";
import { computeHealthSummary, renderOverview } from "./modules/overview.js";
import {
  renderFlowDetail,
  renderPageDetail,
  renderApiDetail,
  renderLogicView,
  updateBrowserLiveProgress,
} from "./modules/check-detail.js";
import { renderDocsView } from "./modules/docs-view.js";
import { renderSettingsView } from "./modules/settings-view.js";

/** @type {any} */
let state = null;
/** @type {any} */
let configData = null;
/** @type {any} */
let liveAuthStatus = null;
/** @type {any} */
let settingsDraft = null;
/** @type {Record<string, { state: "idle"|"testing"|"pass"|"fail", message?: string }>} */
let authTestResults = {};
/** @type {Array<{ id: string, name: string }>} */
let availableRuntimes = [];
/** @type {any[]} */
let browsers = [];
/** @type {any[]} */
let historyRuns = [];
/** @type {any} */
let coverage = null;
/** @type {any} */
let agentLogs = null;
/** @type {any} */
let verifyJob = { running: false };
/** @type {Record<string, any>} */
let liveBrowserJobs = {};
/** @type {Record<string, any>} */
let liveApiResponses = {};
/** @type {Record<string, string>} */
let apiRequestBodies = {};
/** @type {Record<string, string>} */
let flowRouteOverrides = {};

let activeView = "overview";
let activeItemId = "";
let lastFlowStoryId = "";
let railSearch = "";
let selectedAccount = "guest";
let selectedBrowser = "chromium";
let selectedApiMethod = "GET";
let apiBusy = false;
let rescanBusy = false;
let docsQuery = "";
let docsDomain = "All";
let settingsTab = "runtime";
let settingsSaving = false;
let watchEnabled = false;
let watchPollTimer = 0;
let lastWatchTriggerCount = 0;
let lastWatchChangeAtMs = 0;
let verifyPollTimer = 0;
let verifyPollFromWatch = false;
/** @type {Map<string, number>} */
const browserPollTimers = new Map();
/** @type {Map<string, string>} */
const activeBrowserJobByKey = new Map();
/** @type {Map<string, number>} */
const browserPollErrors = new Map();
let sandboxMode = "auto";
/** @type {any} */
let lastSandboxSnapshot = null;
/** @type {any} */
let activeSandboxComp = null;

// DOM refs
const elShell = /** @type {HTMLElement} */ (document.getElementById("shell"));
const elProjectName = /** @type {HTMLElement} */ (document.getElementById("project-name"));
const elRuntimePill = /** @type {HTMLElement} */ (document.getElementById("runtime-pill"));
const elToastStack = /** @type {HTMLElement} */ (document.getElementById("toast-stack"));
const elViewRoot = /** @type {HTMLElement} */ (document.getElementById("view-root"));
const elSandboxView = /** @type {HTMLElement} */ (document.getElementById("sandbox-view"));
const elRailListSection = /** @type {HTMLElement} */ (document.getElementById("rail-list-section"));
const elRailSearch = /** @type {HTMLInputElement} */ (document.getElementById("rail-search"));
const elRailItems = /** @type {HTMLElement} */ (document.getElementById("rail-items"));
const elBtnRunAll = /** @type {HTMLButtonElement} */ (document.getElementById("btn-run-all"));
const elBtnRunAllLabel = /** @type {HTMLElement} */ (document.getElementById("btn-run-all-label"));
const elBtnRunFailed = /** @type {HTMLButtonElement} */ (document.getElementById("btn-run-failed"));
const elBtnReanalyze = /** @type {HTMLButtonElement | null} */ (document.getElementById("btn-reanalyze"));
const elBtnWatch = /** @type {HTMLButtonElement} */ (document.getElementById("btn-watch-toggle"));
const elWatchDot = /** @type {HTMLElement} */ (document.getElementById("watch-dot"));
const elWatchLabel = /** @type {HTMLElement} */ (document.getElementById("watch-label"));
const elSandboxIframe = /** @type {HTMLIFrameElement} */ (document.getElementById("sandbox-iframe"));
const elInterceptGate = /** @type {HTMLElement} */ (document.getElementById("intercept-gate"));
const elGateCall = /** @type {HTMLElement} */ (document.getElementById("gate-call"));
const elGateButtons = /** @type {HTMLElement} */ (document.getElementById("gate-buttons"));

// ============================================================================
// Floating Toast Stack (stacked, persistent errors, hover/focus pause, keyed)
// ============================================================================

let toastSeq = 0;
/**
 * @typedef {{
 *   id: string,
 *   key: string | null,
 *   el: HTMLElement,
 *   sticky: boolean,
 *   timeoutMs: number,
 *   remainingMs: number,
 *   startedAt: number,
 *   timerId: number,
 *   hovered: boolean,
 *   focused: boolean,
 *   dismissed: boolean,
 * }} ToastEntry
 */
/** @type {Map<string, ToastEntry>} */
const activeToasts = new Map();
/** @type {Map<string, string>} */
const toastKeyToId = new Map();

/** @param {ToastEntry} entry */
function clearToastTimer(entry) {
  if (entry.timerId) {
    window.clearTimeout(entry.timerId);
    entry.timerId = 0;
  }
}

/** @param {ToastEntry} entry */
function dismissToast(entry) {
  if (entry.dismissed) return;
  entry.dismissed = true;
  clearToastTimer(entry);
  activeToasts.delete(entry.id);
  if (entry.key && toastKeyToId.get(entry.key) === entry.id) {
    toastKeyToId.delete(entry.key);
  }
  entry.el.remove();
}

/** @param {ToastEntry} entry */
function pauseToastTimer(entry) {
  if (!entry.timerId) return;
  clearToastTimer(entry);
  const elapsed = Date.now() - entry.startedAt;
  entry.remainingMs = Math.max(1500, entry.remainingMs - elapsed);
}

/** @param {ToastEntry} entry */
function resumeToastTimer(entry) {
  if (entry.dismissed || entry.sticky || entry.hovered || entry.focused) return;
  clearToastTimer(entry);
  entry.startedAt = Date.now();
  entry.timerId = window.setTimeout(() => dismissToast(entry), Math.max(500, entry.remainingMs));
}

/**
 * Populates/updates the visual contents and ARIA semantics of a toast element.
 * @param {HTMLElement} el
 * @param {string} message
 * @param {"neutral"|"pass"|"fail"|"warn"} tone
 * @param {string | undefined} title
 * @param {() => void} onDismiss
 */
function applyToastContent(el, message, tone, title, onDismiss) {
  const toneCls =
    tone === "pass"
      ? "toast-pass"
      : tone === "fail"
        ? "toast-fail"
        : tone === "warn"
          ? "toast-warn"
          : "toast-neutral";
  const dotCls =
    tone === "pass"
      ? "dot-pass"
      : tone === "fail"
        ? "dot-fail"
        : tone === "warn"
          ? "dot-warn"
          : "dot-idle";

  el.className = `toast-item ${toneCls}`;
  el.setAttribute("role", tone === "fail" || tone === "warn" ? "alert" : "status");
  el.setAttribute("aria-live", tone === "fail" ? "assertive" : "polite");
  el.innerHTML = `
    <div class="toast-main">
      <span class="status-dot ${dotCls} toast-dot" aria-hidden="true"></span>
      <div class="toast-copy">
        ${title ? `<div class="toast-title">${esc(title)}</div>` : ""}
        <div class="toast-message">${esc(message)}</div>
      </div>
    </div>
    <button type="button" class="toast-close" aria-label="Dismiss notification" title="Dismiss">×</button>
  `;
  el.querySelector(".toast-close")?.addEventListener("click", onDismiss);
}

/**
 * Displays a stacked floating toast notification in the bottom-right `#toast-stack`.
 * Backward compatible with `showToast(msg, tone)`.
 * - `"fail"` and `"warn"` toasts are sticky by default (never auto-dismissed unless `sticky: false`).
 * - `"pass"` and `"neutral"` toasts default to `8000ms` and pause on hover/focus.
 * - Providing `options.key` updates/replaces an active toast with the same key in place and cancels its old timer.
 * @param {string} message
 * @param {"neutral"|"pass"|"fail"|"warn"} [tone]
 * @param {{ key?: string, sticky?: boolean, timeoutMs?: number, title?: string }} [options]
 */
function showToast(message, tone = "neutral", options = {}) {
  if (!elToastStack) return;
  const key = typeof options?.key === "string" && options.key.trim() ? options.key.trim() : null;
  const sticky =
    options?.sticky !== undefined
      ? Boolean(options.sticky)
      : tone === "fail" || tone === "warn";
  const timeoutMs =
    typeof options?.timeoutMs === "number" && options.timeoutMs > 0 ? options.timeoutMs : 8000;
  const title = typeof options?.title === "string" && options.title.trim() ? options.title.trim() : undefined;

  if (key && toastKeyToId.has(key)) {
    const existingId = toastKeyToId.get(key);
    const existing = existingId ? activeToasts.get(existingId) : undefined;
    if (existing && !existing.dismissed) {
      clearToastTimer(existing);
      existing.sticky = sticky;
      existing.timeoutMs = timeoutMs;
      existing.remainingMs = timeoutMs;
      applyToastContent(existing.el, message, tone, title, () => dismissToast(existing));
      if (!sticky) {
        resumeToastTimer(existing);
      }
      return;
    }
  }

  // Keep toast stack bounded by evicting the oldest non-sticky toast if crowded
  if (activeToasts.size >= 6) {
    for (const candidate of activeToasts.values()) {
      if (!candidate.sticky) {
        dismissToast(candidate);
        break;
      }
    }
  }

  const id = `toast_${++toastSeq}`;
  const el = document.createElement("div");
  /** @type {ToastEntry} */
  const entry = {
    id,
    key,
    el,
    sticky,
    timeoutMs,
    remainingMs: timeoutMs,
    startedAt: 0,
    timerId: 0,
    hovered: false,
    focused: false,
    dismissed: false,
  };

  applyToastContent(el, message, tone, title, () => dismissToast(entry));

  el.addEventListener("mouseenter", () => {
    entry.hovered = true;
    pauseToastTimer(entry);
  });
  el.addEventListener("mouseleave", () => {
    entry.hovered = false;
    resumeToastTimer(entry);
  });
  el.addEventListener("focusin", () => {
    entry.focused = true;
    pauseToastTimer(entry);
  });
  el.addEventListener("focusout", (ev) => {
    const next = /** @type {Node | null} */ (ev.relatedTarget);
    if (!next || !el.contains(next)) {
      entry.focused = false;
      resumeToastTimer(entry);
    }
  });

  activeToasts.set(id, entry);
  if (key) toastKeyToId.set(key, id);
  elToastStack.appendChild(el);

  if (!sticky) {
    resumeToastTimer(entry);
  }
}

// ============================================================================
// DOM Preservation Helpers
// ============================================================================

/**
 * Runs `renderFn` while preserving open `<details>` elements inside `root`.
 * @param {HTMLElement} root
 * @param {() => void} renderFn
 */
function renderPreservingDetails(root, renderFn) {
  /** @type {Set<string>} */
  const openKeys = new Set();
  root.querySelectorAll("details").forEach((el, idx) => {
    if (/** @type {HTMLDetailsElement} */ (el).open) {
      openKeys.add(el.getAttribute("data-details-key") || String(idx));
    }
  });
  renderFn();
  if (openKeys.size > 0) {
    root.querySelectorAll("details").forEach((el, idx) => {
      const k = el.getAttribute("data-details-key") || String(idx);
      if (openKeys.has(k)) {
        /** @type {HTMLDetailsElement} */ (el).open = true;
      }
    });
  }
}

/**
 * Checks whether a single browser job key corresponds to the currently displayed page/flow.
 * @param {string} key
 * @returns {boolean}
 */
function isViewingBrowserJobKey(key) {
  if (key.startsWith("story:")) {
    return activeView === "flows" && activeItemId === key.slice("story:".length);
  }
  if (key.startsWith("page:")) {
    return activeView === "pages" && activeItemId === key.slice("page:".length);
  }
  return false;
}

// ============================================================================
// Config / URL / State Accessors
// ============================================================================

function getBaseUrl() {
  const engines = configData?.plugins?.engines || state?.config?.plugins?.engines || [];
  const b = engines.find((e) => e.kind === "browser");
  const a = engines.find((e) => e.kind === "http-api");
  return b?.base_url || a?.base_url || "http://localhost:3000";
}

function getApiMode() {
  const rtId = state?.spec?.runtime?.id || "";
  if (["go-http", "elixir-phoenix", "python-fastapi-django", "php-laravel", "rust-web", "nodejs"].includes(rtId)) {
    return "live_http";
  }
  const engines = configData?.plugins?.engines || state?.config?.plugins?.engines || [];
  const a = engines.find((e) => e.kind === "http-api");
  return a?.mode || "live_http";
}

function getRouteParams() {
  const engines = configData?.plugins?.engines || state?.config?.plugins?.engines || [];
  const b = engines.find((e) => e.kind === "browser");
  return b?.route_params || {};
}

function getAccounts() {
  const list = configData?.accounts || state?.config?.accounts || [];
  return list.length ? list : [{ id: "guest", label: "Guest", role: "guest", auth: "none" }];
}

function ensureSettingsDraft() {
  if (!settingsDraft) {
    settingsDraft = structuredClone(configData || state?.config || {});
  }
  return settingsDraft;
}

function syncUrl() {
  const params = new URLSearchParams();
  if (activeView && activeView !== "overview") params.set("view", activeView);
  if (activeItemId) params.set("id", activeItemId);
  const qs = params.toString();
  const next = qs ? `?${qs}` : window.location.pathname;
  window.history.replaceState(null, "", next);
}

function readInitialUrl() {
  const params = new URLSearchParams(window.location.search);
  const v = params.get("view");
  const id = params.get("id") || "";
  if (v && ["overview", "flows", "pages", "apis", "logic", "components", "docs", "settings"].includes(v)) {
    activeView = v;
    activeItemId = id;
  }
}

// ============================================================================
// Topbar & Left Rail Rendering
// ============================================================================

function updateTopbarAndRailCounts() {
  if (!state) return;
  const spec = state.spec || {};
  const h = computeHealthSummary(state);

  elProjectName.textContent = spec.project_name || "Project";
  document.title = `Yanluo · ${spec.project_name || "Workbench"}`;

  if (spec.runtime?.name) {
    const ver = spec.runtime.version ? ` ${spec.runtime.version}` : "";
    elRuntimePill.textContent = `${spec.runtime.name}${ver}`;
    elRuntimePill.classList.remove("hidden");
  } else {
    elRuntimePill.classList.add("hidden");
  }

  // Overview badge
  const ovDot = document.getElementById("nav-overview-dot");
  const ovBadge = document.getElementById("nav-overview-badge");
  const hasVerifyErr = !verifyJob?.running && Boolean(verifyJob?.error);
  if (ovDot) {
    ovDot.className = `status-dot ${
      hasVerifyErr || h.totalFailed > 0
        ? "dot-fail"
        : h.totalWarn > 0
          ? "dot-warn"
          : h.totalChecked > 0
            ? "dot-pass"
            : "dot-idle"
    }`;
  }
  if (ovBadge) {
    ovBadge.textContent = h.totalChecked > 0 ? `${h.totalPassed}/${Math.max(h.totalDiscovered, h.totalChecked)}` : "—";
  }

  // Show ONLY categories that actually exist in this project
  const map = [
    { id: "flows", stats: h.flows },
    { id: "pages", stats: h.pages },
    { id: "apis", stats: h.apis },
    { id: "logic", stats: h.logic },
    { id: "components", stats: h.components },
  ];
  for (const item of map) {
    const navBtn = document.getElementById(`nav-${item.id}`);
    const countEl = document.getElementById(`count-${item.id}`);
    const dotEl = document.getElementById(`dot-${item.id}`);
    if (navBtn) navBtn.classList.toggle("hidden", item.stats.total === 0);
    if (countEl) countEl.textContent = String(item.stats.total);
    if (dotEl) {
      dotEl.className = `status-dot ${
        item.stats.fail > 0 ? "dot-fail" : item.stats.warn > 0 ? "dot-warn" : item.stats.checked > 0 ? "dot-pass" : "dot-idle"
      }`;
    }
  }

  const docsCount = document.getElementById("count-docs");
  if (docsCount) {
    docsCount.textContent = String((spec.stories || []).length + (spec.api_routes || []).length);
  }

  // Active nav highlight
  document.querySelectorAll(".rail-link").forEach((btn) => {
    btn.classList.toggle("active", btn.getAttribute("data-view") === activeView);
  });

  // Topbar Run / Failed buttons
  const running = Boolean(verifyJob?.running);
  elBtnRunAll.disabled = running;
  elBtnRunAllLabel.textContent = running ? "Running…" : "Run Checks";
  elBtnRunFailed.classList.toggle("hidden", running || h.totalFailed === 0);

  // Watch button
  elBtnWatch.setAttribute("aria-pressed", watchEnabled ? "true" : "false");
  elWatchDot.className = `status-dot ${watchEnabled ? "dot-pass" : "dot-idle"}`;
  elWatchLabel.textContent = watchEnabled ? "Watching" : "Watch";
}

function getItemsForActiveCategory() {
  const spec = state?.spec || {};
  if (activeView === "flows") {
    const resMap = new Map(extractBrowserResults(state).stories.map((r) => [r.id || r.story_id, r]));
    return (spec.stories || []).map((s) => {
      const r = resMap.get(s.id);
      const liveJob = liveBrowserJobs[`story:${s.id}`];
      const status = liveJob?.error && !liveJob?.running ? "fail" : r ? classifyBrowserItem(r) : "idle";
      return {
        id: s.id,
        title: s.title,
        sub: s.target || "/",
        group: s.feature || "General",
        status,
        raw: s,
      };
    });
  }
  if (activeView === "pages") {
    const resMap = new Map(extractBrowserResults(state).pages.map((r) => [r.route_pattern || r.route, r]));
    return (spec.pages || []).map((p) => {
      const r = resMap.get(p.route);
      const liveJob = liveBrowserJobs[`page:${p.route}`];
      const status = liveJob?.error && !liveJob?.running ? "fail" : r ? classifyBrowserItem(r) : "idle";
      const seg = p.route.split("/").filter(Boolean)[0] || "Root";
      const isDynFirst =
        seg.startsWith("[") || seg.startsWith("{") || seg.startsWith(":") || seg.startsWith("<");
      const depth = getStoriesForPage(p, spec).length > 0 ? "spec" : "smoke";
      return {
        id: p.route,
        title: p.route,
        sub: p.file_path || "",
        group: isDynFirst ? (/lang|locale/i.test(seg) ? "Localized" : "Dynamic") : seg,
        status,
        depth,
        raw: p,
      };
    });
  }
  if (activeView === "apis") {
    /** @type {Map<string, any>} */
    const resMap = new Map();
    for (const r of extractApiResults(state)) {
      const compStr = String(r.component || "").trim();
      const routeKey = compStr.includes(" ") ? compStr.split(/\s+/).slice(1).join(" ") : (r.route || compStr);
      const prev = resMap.get(routeKey);
      if (!prev || r.passed === false) resMap.set(routeKey, r);
    }
    return (spec.api_routes || []).map((a) => {
      const r = resMap.get(a.route);
      const status = !r ? "idle" : r.passed === false || r.ok === false ? "fail" : "pass";
      const depth = getHttpContractsForRoute(a, spec).length > 0 ? "spec" : "smoke";
      return {
        id: a.route,
        title: a.route,
        sub: `${(a.methods || ["GET"]).join(", ")}${a.requires_auth ? " · auth" : ""}`,
        group: a.requires_auth ? "Protected" : "Public",
        status,
        depth,
        raw: a,
      };
    });
  }
  if (activeView === "components") {
    return (spec.ui_components || []).map((c) => ({
      id: c.name,
      title: c.name,
      sub: c.module_path || "",
      group: c.actions?.length ? "Verified Contracts" : "Components",
      status: c.actions?.length ? "pass" : "idle",
      raw: c,
    }));
  }
  return [];
}

function renderRailItems() {
  const showList = ["flows", "pages", "apis", "components"].includes(activeView);
  elRailListSection.classList.toggle("hidden", !showList);
  if (!showList) return;

  const items = getItemsForActiveCategory();
  const q = railSearch.trim().toLowerCase();
  const filtered = q
    ? items.filter((it) => `${it.title} ${it.sub} ${it.group} ${it.depth || ""}`.toLowerCase().includes(q))
    : items;

  if (!activeItemId && filtered.length) {
    activeItemId = filtered[0].id;
  } else if (activeItemId && !items.some((it) => it.id === activeItemId) && filtered.length) {
    activeItemId = filtered[0].id;
  }

  /** @type {Map<string, any[]>} */
  const groups = new Map();
  for (const it of filtered) {
    const list = groups.get(it.group) || [];
    list.push(it);
    groups.set(it.group, list);
  }

  const html = [];
  for (const [groupName, groupItems] of groups.entries()) {
    if (groups.size > 1) {
      html.push(`<div class="rail-group-label">${esc(groupName)}</div>`);
    }
    for (const it of groupItems) {
      const dot =
        it.status === "pass" ? "dot-pass" : it.status === "fail" ? "dot-fail" : it.status === "warn" ? "dot-warn" : "dot-idle";
      const depthTag =
        it.depth === "spec"
          ? `<span class="rail-tag rail-tag-spec">Spec</span>`
          : it.depth === "smoke"
            ? `<span class="rail-tag rail-tag-smoke">Smoke</span>`
            : "";
      html.push(`
        <button type="button" class="rail-item ${it.id === activeItemId ? "active" : ""}" data-rail-id="${esc(it.id)}">
          <div class="rail-item-copy">
            <span class="rail-item-title">${esc(it.title)}</span>
            <span class="rail-item-sub">${esc(it.sub)}</span>
          </div>
          <span class="rail-item-meta">
            ${depthTag}
            <span class="status-dot ${dot}" aria-hidden="true"></span>
          </span>
        </button>`);
    }
  }

  elRailItems.innerHTML = html.length
    ? html.join("")
    : `<div class="muted-sm" style="padding:14px 10px">No matches</div>`;

  elRailItems.querySelectorAll("[data-rail-id]").forEach((btn) => {
    btn.addEventListener("click", () => {
      activeItemId = btn.getAttribute("data-rail-id") || "";
      if (window.innerWidth <= 860) {
        elShell.classList.add("rail-collapsed");
        document.getElementById("btn-toggle-rail")?.setAttribute("aria-expanded", "false");
      }
      syncUrl();
      renderRailItems();
      renderMainView();
    });
  });
}

// ============================================================================
// Main View Renderer
// ============================================================================

function renderMainView() {
  if (!state) return;

  const isSandbox = activeView === "components";
  elViewRoot.classList.toggle("hidden", isSandbox);
  elSandboxView.classList.toggle("hidden", !isSandbox);

  if (activeView === "overview") {
    delete elViewRoot.dataset.liveJobKey;
    renderOverview(elViewRoot, {
      state,
      verifyJob,
      historyRuns,
      coverage,
      agentLogs,
      onNavigate: (view, id = "") => navigateTo(view, id),
      onRunAll: () => triggerFullVerify({}),
      onRunFailed: () => triggerFullVerify({ mode: "failed" }),
    });
    return;
  }

  if (activeView === "flows") {
    const stories = state.spec?.stories || [];
    const story = stories.find((s) => s.id === activeItemId) || stories[0] || null;
    if (story && story.id !== activeItemId) activeItemId = story.id;
    // Default selectedAccount from story.role ONLY when switching to a new story
    if (story && story.id !== lastFlowStoryId) {
      lastFlowStoryId = story.id;
      if (story.role && getAccounts().some((a) => a.id === story.role)) {
        selectedAccount = story.role;
      }
    }
    const lastResult = extractBrowserResults(state).stories.find((r) => (r.id || r.story_id) === story?.id) || null;
    const liveJob = story ? liveBrowserJobs[`story:${story.id}`] || null : null;
    renderFlowDetail(elViewRoot, {
      story,
      lastResult,
      liveJob,
      accounts: getAccounts(),
      selectedAccount,
      browsers,
      selectedBrowser,
      baseUrl: getBaseUrl(),
      routeOverride: story ? flowRouteOverrides[story.id] || "" : "",
      onRouteOverrideChange: (sid, val) => {
        flowRouteOverrides[sid] = val;
      },
      onAccountChange: (id) => {
        selectedAccount = id;
      },
      onBrowserChange: (id) => {
        selectedBrowser = id;
      },
      onRunFlow: (st, routeOverride) =>
        triggerSingleBrowserRun({
          key: `story:${st.id}`,
          story: st,
          route: routeOverride,
          accountId: selectedAccount,
        }),
    });
    return;
  }

  if (activeView === "pages") {
    const pages = state.spec?.pages || [];
    const page = pages.find((p) => p.route === activeItemId) || pages[0] || null;
    if (page && page.route !== activeItemId) activeItemId = page.route;
    const lastResult = extractBrowserResults(state).pages.find((r) => (r.route_pattern || r.route) === page?.route) || null;
    const liveJob = page ? liveBrowserJobs[`page:${page.route}`] || null : null;
    renderPageDetail(elViewRoot, {
      page,
      lastResult,
      liveJob,
      matchedStories: page ? getStoriesForPage(page, state.spec) : [],
      onOpenStory: (storyId) => navigateTo("flows", storyId),
      accounts: getAccounts(),
      selectedAccount,
      browsers,
      selectedBrowser,
      baseUrl: getBaseUrl(),
      routeParams: getRouteParams(),
      onAccountChange: (id) => {
        selectedAccount = id;
      },
      onBrowserChange: (id) => {
        selectedBrowser = id;
      },
      onRunPage: (pg, resolved) =>
        triggerSingleBrowserRun({
          key: `page:${pg.route}`,
          route: resolved,
          routePattern: pg.route,
          accountId: selectedAccount,
        }),
    });
    return;
  }

  if (activeView === "apis") {
    const apis = state.spec?.api_routes || [];
    const apiRoute = apis.find((a) => a.route === activeItemId) || apis[0] || null;
    if (apiRoute && apiRoute.route !== activeItemId) activeItemId = apiRoute.route;
    const lastVerifyResult = extractApiResults(state).find((r) => {
      const compStr = String(r.component || "").trim();
      const routeKey = compStr.includes(" ") ? compStr.split(/\s+/).slice(1).join(" ") : (r.route || compStr);
      return routeKey === apiRoute?.route;
    }) || null;
    renderApiDetail(elViewRoot, {
      apiRoute,
      lastVerifyResult,
      liveResponse: apiRoute ? liveApiResponses[apiRoute.route] || null : null,
      matchedContracts: apiRoute ? getHttpContractsForRoute(apiRoute, state.spec) : [],
      busy: apiBusy,
      accounts: getAccounts(),
      selectedAccount,
      selectedMethod: selectedApiMethod,
      requestBody: apiRoute ? apiRequestBodies[apiRoute.route] ?? "{}" : "{}",
      onBodyChange: (routeKey, val) => {
        apiRequestBodies[routeKey] = val;
      },
      onAccountChange: (id) => {
        selectedAccount = id;
      },
      onMethodChange: (m) => {
        selectedApiMethod = m;
        renderPreservingDetails(elViewRoot, () => renderMainView());
      },
      onVerifyRoute: () => {},
      onSendRequest: async (routeObj, method, bodyText) => {
        if (apiBusy) return;
        if (["POST", "PUT", "PATCH"].includes(method)) {
          apiRequestBodies[routeObj.route] = bodyText;
        }
        apiBusy = true;
        renderPreservingDetails(elViewRoot, () => renderMainView());
        try {
          const resolved = resolveRoutePath(routeObj.route, getRouteParams());
          const resp = await invokeApiRoute({
            route: resolved,
            route_pattern: routeObj.route,
            file_path: routeObj.file_path,
            method,
            mode: getApiMode(),
            account_id: selectedAccount,
            base_url: getBaseUrl(),
            body: bodyText && bodyText.trim() ? bodyText : undefined,
          });
          const data = resp.data || { ok: false, status: resp.status, error: "Empty response from API runner" };
          liveApiResponses[routeObj.route] = data;
          if (data.live_auth) {
            liveAuthStatus = data.live_auth;
          }
          const httpStatus = typeof data.status === "number" ? data.status : null;
          if (!resp.ok || data.ok === false || data.error || (httpStatus !== null && httpStatus >= 500)) {
            showToast(
              data.error || (httpStatus !== null ? `${method} ${resolved} failed with HTTP ${httpStatus}` : "API request failed"),
              "fail",
              { key: "api-run" }
            );
          } else if (httpStatus !== null && httpStatus >= 400) {
            showToast(`${method} ${resolved} returned HTTP ${httpStatus}`, "warn", { key: "api-run" });
          } else {
            showToast(
              `${method} ${resolved} → HTTP ${httpStatus ?? resp.status}`,
              "pass",
              { key: "api-run" }
            );
          }
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          liveApiResponses[routeObj.route] = { ok: false, error: `Network error: ${msg}` };
          showToast(`API request failed: ${msg}`, "fail", { key: "api-run" });
        } finally {
          apiBusy = false;
          if (activeView === "apis") {
            renderPreservingDetails(elViewRoot, () => renderMainView());
          }
        }
      },
    });
    return;
  }

  if (activeView === "logic") {
    renderLogicView(elViewRoot, {
      cases: state.spec?.logic_cases || [],
      results: state.logic_report?.results || [],
      running: Boolean(verifyJob?.running),
      onRunLogic: () => triggerFullVerify({ engine: "yanluo-core" }),
    });
    return;
  }

  if (activeView === "components") {
    const comps = state.spec?.ui_components || [];
    const comp = comps.find((c) => c.name === activeItemId) || comps[0] || null;
    if (comp) {
      const titleEl = document.getElementById("sandbox-title");
      const fileEl = document.getElementById("sandbox-file-path");
      if (titleEl) titleEl.textContent = comp.name;
      if (fileEl) fileEl.textContent = comp.module_path || "Component";
      loadSandboxComponent(comp);
    }
    return;
  }

  if (activeView === "docs") {
    delete elViewRoot.dataset.liveJobKey;
    renderDocsView(elViewRoot, state, {
      query: docsQuery,
      domain: docsDomain,
      onQuery: (q) => {
        docsQuery = q;
      },
      onDomain: (d) => {
        docsDomain = d;
      },
      onJumpStory: (id) => navigateTo("flows", id),
    });
    return;
  }

  if (activeView === "settings") {
    const draft = ensureSettingsDraft();
    renderSettingsView(elViewRoot, {
      state,
      draft,
      availableRuntimes,
      browsers,
      agentLogs,
      liveAuth: liveAuthStatus,
      authTestResults,
      activeTab: settingsTab,
      saving: settingsSaving,
      onTabChange: (tab) => {
        settingsTab = tab;
        renderPreservingDetails(elViewRoot, () => renderMainView());
      },
      onSaveConfig: async (nextCfg) => {
        if (settingsSaving) return;
        settingsSaving = true;
        renderPreservingDetails(elViewRoot, () => renderMainView());
        try {
          const res = await postYanluoConfig(nextCfg);
          if (res.ok) {
            configData = res.data?.config || nextCfg;
            if (res.data?.live_auth) liveAuthStatus = res.data.live_auth;
            settingsDraft = structuredClone(configData);
            showToast("Saved yanluo.config.json", "pass", { key: "settings" });
            await refreshAllData({ resetSettingsDraft: true });
          } else {
            showToast(`Failed to save config: ${res.data?.error || "Unknown error"}`, "fail", { key: "settings" });
          }
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          showToast(`Failed to save config: ${msg}`, "fail", { key: "settings" });
        } finally {
          settingsSaving = false;
          if (activeView === "settings") {
            renderPreservingDetails(elViewRoot, () => renderMainView());
          }
        }
      },
      onSaveSnapshot: async () => {
        try {
          const res = await saveSnapshot();
          if (res.ok) {
            showToast("Updated yanluo.snapshot.json", "pass", { key: "settings" });
            await refreshStateGently({ source: "snapshot" });
          } else {
            showToast(`Snapshot failed: ${res.data?.error || "Unknown error"}`, "fail", { key: "settings" });
          }
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          showToast(`Snapshot failed: ${msg}`, "fail", { key: "settings" });
        }
      },
      onTestAccountLogin: async (accountId, baseUrl) => {
        authTestResults[accountId] = { state: "testing" };
        if (activeView === "settings") {
          renderPreservingDetails(elViewRoot, () => renderMainView());
        }
        try {
          const res = await testAccountLogin(accountId, baseUrl);
          if (res.data?.live_auth) {
            liveAuthStatus = res.data.live_auth;
          }
          if (res.ok && res.data?.ok !== false) {
            const identity = res.data?.user?.email || res.data?.user?.name || accountId;
            authTestResults[accountId] = { state: "pass", message: identity };
            showToast(`Sign-in succeeded for "${accountId}" (${identity}).`, "pass", { key: "auth-test" });
          } else {
            const errMsg = res.data?.error || `Sign-in failed (HTTP ${res.status || "error"})`;
            authTestResults[accountId] = { state: "fail", message: errMsg };
            showToast(errMsg, "fail", { key: "auth-test", title: `Sign-in failed (${accountId})` });
          }
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          authTestResults[accountId] = { state: "fail", message: msg };
          showToast(msg, "fail", { key: "auth-test", title: `Sign-in failed (${accountId})` });
        } finally {
          if (activeView === "settings") {
            renderPreservingDetails(elViewRoot, () => renderMainView());
          }
        }
      },
    });
  }
}

// ============================================================================
// Component Sandbox
// ============================================================================

/** @param {any} comp */
async function loadSandboxComponent(comp) {
  activeSandboxComp = comp;
  lastSandboxSnapshot = null;
  elInterceptGate.classList.add("hidden");
  const statusEl = document.getElementById("sandbox-status");
  if (statusEl) statusEl.textContent = "Building sandbox…";
  try {
    const res = await selectSandboxComponent(comp.name, comp.module_path || "");
    if (res.ok) {
      elSandboxIframe.src = `/sandbox/frame.html?v=${Date.now()}`;
      if (statusEl) statusEl.textContent = "Ready";
    } else {
      if (statusEl) statusEl.textContent = "Unavailable";
      if (res.data?.error) {
        showToast(`Sandbox build failed: ${res.data.error}`, "fail", { key: "sandbox" });
      }
    }
  } catch (err) {
    if (statusEl) statusEl.textContent = "Unavailable";
    const msg = err instanceof Error ? err.message : String(err);
    showToast(`Sandbox load failed: ${msg}`, "fail", { key: "sandbox" });
  }
  renderSandboxEffectsPanel();
}

function renderSandboxEffectsPanel() {
  const effectsBody = document.getElementById("sandbox-effects-body");
  if (!effectsBody) return;
  const actions = activeSandboxComp?.actions || [];
  const called = Array.isArray(lastSandboxSnapshot?.calledEffects) ? lastSandboxSnapshot.calledEffects : [];
  const uniqueEffects = Array.from(new Set(called));

  const parts = [];
  if (actions.length) {
    parts.push(
      actions
        .map(
          (a) =>
            `<div style="margin-bottom:10px"><strong>${esc(a.trigger)} → ${esc(a.target_effect)}</strong><div class="muted-sm">${(a.branches || []).map((b) => esc(b.outcome)).join(" · ")}</div></div>`
        )
        .join("")
    );
  }
  if (uniqueEffects.length) {
    parts.push(
      `<div style="margin-top:${actions.length ? "12px" : "0"}">
         <div class="eyebrow" style="margin-bottom:8px">Intercepted calls (${uniqueEffects.length}) · click an outcome then Reset to replay</div>
         <div class="check-list" style="border:1px solid var(--border);border-radius:var(--radius-sm)">
           ${uniqueEffects
             .map(
               (eff) => `
               <div class="check-row">
                 <code class="mono-sm">${esc(eff)}</code>
                 <div class="check-row-actions">
                   <button type="button" class="btn btn-sm" data-preselect-eff="${esc(eff)}" data-preselect-out="ok">ok</button>
                   <button type="button" class="btn btn-sm" data-preselect-eff="${esc(eff)}" data-preselect-out="error">error</button>
                   <button type="button" class="btn btn-sm" data-preselect-eff="${esc(eff)}" data-preselect-out="network_error">network_error</button>
                 </div>
               </div>`
             )
             .join("")}
         </div>
       </div>`
    );
  }

  effectsBody.innerHTML = parts.length
    ? parts.join("")
    : `<p class="muted-sm">No intercepted calls or <code>@ui.action</code> contracts yet. Interact with the component above to inspect its calls.</p>`;

  effectsBody.querySelectorAll("[data-preselect-eff]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const eff = btn.getAttribute("data-preselect-eff") || "";
      const out = btn.getAttribute("data-preselect-out") || "ok";
      const payload =
        out === "network_error"
          ? { _yanluoHttp: { networkError: true } }
          : out === "error"
            ? { _yanluoHttp: { status: 400, body: { error: "Simulated error" } } }
            : { _yanluoHttp: { status: 200, body: { ok: true, status: "ok", authenticated: false, needs_setup: false } } };
      elSandboxIframe.contentWindow?.postMessage(
        { target: "yanluo-sandbox", cmd: "set_preselect", effectName: eff, selection: { outcome: out, payload } },
        "*"
      );
      showToast(`Preselected "${out}" for ${eff} — click Reset to replay`, "pass", { key: "sandbox" });
    });
  });
}

// ============================================================================
// Navigation
// ============================================================================

/** @param {string} view @param {string} [id] */
function navigateTo(view, id = "") {
  const prevView = activeView;
  activeView = view;
  activeItemId = id;
  railSearch = "";
  elRailSearch.value = "";
  if (view === "settings" && prevView !== "settings") {
    settingsDraft = structuredClone(configData || state?.config || {});
  } else if (view !== "settings" && prevView === "settings") {
    settingsDraft = null;
  }
  if (window.innerWidth <= 860 && ["overview", "docs", "settings", "logic"].includes(view)) {
    elShell.classList.add("rail-collapsed");
    document.getElementById("btn-toggle-rail")?.setAttribute("aria-expanded", "false");
  }
  syncUrl();
  updateTopbarAndRailCounts();
  renderRailItems();
  renderMainView();
}

// ============================================================================
// Full Verification Polling
// ============================================================================

/** @param {Record<string, any>} payload */
async function triggerFullVerify(payload) {
  try {
    const res = await startVerify(payload);
    if (res.data?.noop) {
      showToast(res.data.message || "Nothing to re-run.", "pass", { key: "verify" });
      return;
    }
    if (!res.ok) {
      showToast(res.data?.error || "Failed to start verification", "fail", { key: "verify" });
      return;
    }
    verifyJob = res.data?.job || { running: true };
    verifyPollFromWatch = false;
    updateTopbarAndRailCounts();
    if (activeView === "overview" || activeView === "logic") {
      renderPreservingDetails(elViewRoot, () => renderMainView());
    }
    pollVerifyStatus();
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    showToast(`Failed to start verification: ${msg}`, "fail", { key: "verify" });
  }
}

/** @param {{ fromWatch?: boolean }} [opts] */
function pollVerifyStatus(opts = {}) {
  if (opts.fromWatch !== undefined) {
    verifyPollFromWatch = Boolean(opts.fromWatch);
  }
  window.clearTimeout(verifyPollTimer);
  verifyPollTimer = window.setTimeout(async () => {
    verifyPollTimer = 0;
    const toastKey = verifyPollFromWatch ? "watch" : "verify";
    const prefix = verifyPollFromWatch ? "Watch run" : "Verification";
    try {
      const st = await fetchVerifyStatus();
      verifyJob = st?.job || { running: false };
      if (verifyJob.running) {
        updateTopbarAndRailCounts();
        if (activeView === "overview") {
          renderPreservingDetails(elViewRoot, () => renderMainView());
        }
        pollVerifyStatus();
        return;
      }

      // Surface backend verification errors prominently instead of showing stale pass counts
      if (verifyJob.error) {
        updateTopbarAndRailCounts();
        if (activeView === "overview" || activeView === "logic") {
          renderPreservingDetails(elViewRoot, () => renderMainView());
        }
        showToast(String(verifyJob.error), "fail", {
          key: toastKey,
          title: `${prefix} failed`,
        });
        verifyPollFromWatch = false;
        return;
      }

      if (st?.state) state = st.state;
      await refreshSecondaryData();
      updateTopbarAndRailCounts();
      renderRailItems();
      reRenderActiveViewSafely({ source: verifyPollFromWatch ? "watch" : "verify" });

      const h = computeHealthSummary(state);
      if (h.totalFailed > 0) {
        showToast(
          `${prefix} finished with ${h.totalFailed} failure${h.totalFailed === 1 ? "" : "s"}.`,
          "fail",
          { key: toastKey }
        );
      } else if (h.totalWarn > 0) {
        showToast(
          `${prefix} finished with ${h.totalWarn} warning${h.totalWarn === 1 ? "" : "s"} (${h.totalPassed} passed).`,
          "warn",
          { key: toastKey }
        );
      } else if (h.totalChecked > 0) {
        showToast(
          verifyPollFromWatch
            ? `Watch run passed (${h.totalPassed} checks).`
            : `All ${h.totalPassed} checks passed.`,
          "pass",
          { key: toastKey }
        );
      } else {
        showToast(`${prefix} finished.`, "neutral", { key: toastKey });
      }
      verifyPollFromWatch = false;
    } catch (err) {
      verifyJob = { running: false, error: err instanceof Error ? err.message : String(err) };
      updateTopbarAndRailCounts();
      if (activeView === "overview") {
        renderPreservingDetails(elViewRoot, () => renderMainView());
      }
      showToast(`Lost connection while polling verification status: ${verifyJob.error}`, "fail", {
        key: toastKey,
      });
      verifyPollFromWatch = false;
    }
  }, 650);
}

// ============================================================================
// Single Browser Job Polling (independent Map per jobId)
// ============================================================================

/** @param {string} jobId */
function stopBrowserJobPoller(jobId) {
  const timer = browserPollTimers.get(jobId);
  if (timer) {
    window.clearTimeout(timer);
    browserPollTimers.delete(jobId);
  }
  browserPollErrors.delete(jobId);
}

/** @param {{ key: string, route?: string, routePattern?: string, story?: any, accountId?: string }} req */
async function triggerSingleBrowserRun(req) {
  const toastKey = req.key ? `browser-run:${req.key}` : "browser-run";
  const accountId = req.accountId || selectedAccount || "guest";

  /** @type {Record<string, any>} */
  const payload = {
    base_url: getBaseUrl(),
    account_id: accountId,
    browser: selectedBrowser,
    headless: true,
  };

  if (req.story) {
    const storyTarget = req.story.target || "/";
    const explicitOverride = typeof req.route === "string" && req.route.trim() ? req.route.trim() : "";
    // Do NOT pass raw parameterized patterns (e.g. /[lang]/decks/[id], /items/{id}, /users/:id)
    // as `route` unless the user explicitly supplied a route override; omit `route` so
    // `verify-browser.mjs` resolves via `route_params` / discovered routes.
    if (explicitOverride) {
      payload.route = explicitOverride;
    } else if (storyTarget.startsWith("/") && !isParameterizedRoute(storyTarget)) {
      payload.route = storyTarget;
    }
    payload.route_pattern = storyTarget;
    payload.story_id = req.story.id;
    payload.story = req.story;
  } else {
    payload.route = req.route || "/";
    payload.route_pattern = req.routePattern || req.route || "/";
  }

  try {
    const res = await startBrowserRun(payload);
    if (res.data?.live_auth) {
      liveAuthStatus = res.data.live_auth;
    }
    if (!res.ok || !res.data?.job?.job_id) {
      showToast(res.data?.error || "Failed to launch browser check", "fail", {
        key: toastKey,
        title: "Browser check could not start",
      });
      return;
    }

    // Cancel any previous poller for this same target key
    const prevJobId = activeBrowserJobByKey.get(req.key);
    if (prevJobId && prevJobId !== res.data.job.job_id) {
      stopBrowserJobPoller(prevJobId);
    }

    const jobId = String(res.data.job.job_id);
    activeBrowserJobByKey.set(req.key, jobId);
    liveBrowserJobs[req.key] = res.data.job;
    if (isViewingBrowserJobKey(req.key)) {
      renderPreservingDetails(elViewRoot, () => renderMainView());
    }
    pollSingleBrowserJob(req.key, jobId);
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    showToast(`Failed to launch browser check: ${msg}`, "fail", { key: toastKey });
  }
}

/** @param {string} key @param {string} jobId */
function pollSingleBrowserJob(key, jobId) {
  stopBrowserJobPoller(jobId);
  const timerId = window.setTimeout(async () => {
    browserPollTimers.delete(jobId);

    // Ignore stale poll ticks if a newer run superseded this key
    if (activeBrowserJobByKey.get(key) !== jobId) return;

    const toastKey = key ? `browser-run:${key}` : "browser-run";
    const resp = await fetchBrowserRunStatus(jobId);

    // Check again after await in case a newer run started while fetching
    if (activeBrowserJobByKey.get(key) !== jobId) return;

    // 404 or missing job (e.g., evicted after job cap): clean up & warn
    if (resp.status === 404 || (resp.status !== 0 && !resp.data?.job)) {
      activeBrowserJobByKey.delete(key);
      delete liveBrowserJobs[key];
      stopBrowserJobPoller(jobId);
      showToast(
        resp.data?.error || "Browser check job expired or was evicted before completion.",
        "warn",
        { key: toastKey, title: "Browser job unavailable" }
      );
      if (isViewingBrowserJobKey(key)) {
        renderPreservingDetails(elViewRoot, () => renderMainView());
      }
      return;
    }

    // Transient network failure
    if (resp.status === 0 || !resp.data?.job) {
      const errs = (browserPollErrors.get(jobId) || 0) + 1;
      browserPollErrors.set(jobId, errs);
      if (errs < 3) {
        pollSingleBrowserJob(key, jobId);
        return;
      }
      stopBrowserJobPoller(jobId);
      const errMsg = resp.data?.error || "Lost connection while polling browser check.";
      liveBrowserJobs[key] = {
        ...(liveBrowserJobs[key] || { job_id: jobId }),
        running: false,
        finished: true,
        error: errMsg,
      };
      showToast(errMsg, "fail", { key: toastKey, title: "Browser check failed" });
      if (isViewingBrowserJobKey(key)) {
        renderPreservingDetails(elViewRoot, () => renderMainView());
      }
      return;
    }

    browserPollErrors.delete(jobId);
    const job = resp.data.job;
    if (resp.data.live_auth) {
      liveAuthStatus = resp.data.live_auth;
    }
    liveBrowserJobs[key] = job;

    if (job.running) {
      if (isViewingBrowserJobKey(key)) {
        const updatedInPlace = updateBrowserLiveProgress(elViewRoot, key, job);
        if (!updatedInPlace) {
          renderPreservingDetails(elViewRoot, () => renderMainView());
        }
      }
      pollSingleBrowserJob(key, jobId);
      return;
    }

    // Job finished
    stopBrowserJobPoller(jobId);
    if (job.error) {
      showToast(String(job.error), "fail", {
        key: toastKey,
        title: "Browser check failed",
      });
      updateTopbarAndRailCounts();
      renderRailItems();
      if (isViewingBrowserJobKey(key)) {
        renderPreservingDetails(elViewRoot, () => renderMainView());
      }
      return;
    }

    const resCls = job.result ? classifyBrowserItem(job.result) : "pass";
    if (resCls === "fail") {
      showToast(
        job.result?.error || `Browser check failed for ${job.url || key}.`,
        "fail",
        { key: toastKey }
      );
    } else if (resCls === "warn") {
      showToast(
        `Browser check completed with warnings (${job.browser || "Browser"}).`,
        "warn",
        { key: toastKey }
      );
    } else {
      showToast(
        `Browser check passed (${job.browser || "Browser"}).`,
        "pass",
        { key: toastKey }
      );
    }

    await refreshStateGently({ source: "browser", browserKey: key });
  }, 500);

  browserPollTimers.set(jobId, timerId);
}

// ============================================================================
// Watch Mode Polling
// ============================================================================

/** @param {any} watchSt */
function syncWatchBaseline(watchSt) {
  lastWatchTriggerCount = Number(watchSt?.trigger_count || 0);
  lastWatchChangeAtMs = Number(watchSt?.last_change_at_ms || 0);
}

function stopWatchPolling() {
  if (watchPollTimer) {
    window.clearTimeout(watchPollTimer);
    watchPollTimer = 0;
  }
}

function startWatchPolling() {
  stopWatchPolling();
  if (!watchEnabled) return;
  watchPollTimer = window.setTimeout(async () => {
    watchPollTimer = 0;
    if (!watchEnabled) return;
    try {
      const watchSt = await fetchWatchStatus();
      if (watchSt && typeof watchSt.enabled === "boolean" && !watchSt.enabled) {
        watchEnabled = false;
        updateTopbarAndRailCounts();
        return;
      }
      const nextCount = Number(watchSt?.trigger_count || 0);
      const nextChangeMs = Number(watchSt?.last_change_at_ms || 0);
      const triggered =
        nextCount > lastWatchTriggerCount ||
        (nextChangeMs > 0 && nextChangeMs !== lastWatchChangeAtMs);

      if (triggered) {
        syncWatchBaseline(watchSt);
        const latestEvent = Array.isArray(watchSt?.events) ? watchSt.events[0] : null;
        const changeLabel = latestEvent?.file
          ? `File changed (${latestEvent.file}) — running checks…`
          : "File change detected — running checks…";
        showToast(changeLabel, "neutral", { key: "watch", sticky: true });

        const vSt = await fetchVerifyStatus();
        verifyJob = vSt?.job || { running: false };
        if (verifyJob.running) {
          updateTopbarAndRailCounts();
          if (activeView === "overview") {
            renderPreservingDetails(elViewRoot, () => renderMainView());
          }
          pollVerifyStatus({ fromWatch: true });
        } else if (verifyJob.error) {
          updateTopbarAndRailCounts();
          if (activeView === "overview") {
            renderPreservingDetails(elViewRoot, () => renderMainView());
          }
          showToast(String(verifyJob.error), "fail", {
            key: "watch",
            title: "Watch verification failed",
          });
        } else {
          await refreshStateGently({ source: "watch" });
          const h = computeHealthSummary(state);
          if (h.totalFailed > 0) {
            showToast(
              `Watch run finished with ${h.totalFailed} failure${h.totalFailed === 1 ? "" : "s"}.`,
              "fail",
              { key: "watch" }
            );
          } else if (h.totalWarn > 0) {
            showToast(
              `Watch run finished with ${h.totalWarn} warning${h.totalWarn === 1 ? "" : "s"} (${h.totalPassed} passed).`,
              "warn",
              { key: "watch" }
            );
          } else {
            showToast(
              h.totalChecked > 0
                ? `Watch run passed (${h.totalPassed} checks).`
                : "Watch run completed.",
              "pass",
              { key: "watch" }
            );
          }
        }
      }
    } catch {
      // Transient poll failure; keep watching on next interval
    }
    if (watchEnabled) {
      startWatchPolling();
    }
  }, 2500);
}

// ============================================================================
// Data Refreshing (full vs gentle non-destructive updates)
// ============================================================================

/**
 * Re-renders the currently active main view without wiping unsaved forms or iframes.
 * @param {{ source: "verify" | "watch" | "browser" | "snapshot", browserKey?: string }} ctx
 */
function reRenderActiveViewSafely(ctx) {
  if (activeView === "components") return;
  if (activeView === "settings") {
    if (ctx.source === "snapshot") {
      renderPreservingDetails(elViewRoot, () => renderMainView());
    }
    return;
  }
  if (ctx.source === "browser") {
    if (activeView === "overview" || (ctx.browserKey && isViewingBrowserJobKey(ctx.browserKey))) {
      renderPreservingDetails(elViewRoot, () => renderMainView());
    }
    return;
  }
  // Avoid disrupting active text typing in Docs search or API JSON body editor
  const activeEl = document.activeElement;
  if (activeView === "docs" && activeEl && activeEl.id === "docs-search-input") return;
  if (activeView === "apis" && activeEl && activeEl.id === "api-body-input") return;
  renderPreservingDetails(elViewRoot, () => renderMainView());
}

/**
 * Refreshes `/api/state` and secondary data without clobbering Settings drafts or the Component Sandbox iframe.
 * @param {{ source: "verify" | "watch" | "browser" | "snapshot", browserKey?: string }} ctx
 */
async function refreshStateGently(ctx) {
  const st = await fetchState();
  if (st && !st.error) {
    state = st;
    if (st.config) configData = st.config;
  }
  await refreshSecondaryData();
  updateTopbarAndRailCounts();
  renderRailItems();
  reRenderActiveViewSafely(ctx);
}

async function refreshSecondaryData() {
  const [hist, cov, logs] = await Promise.all([
    fetchHistory(10),
    fetchCoverage(),
    fetchLatestAgentLogs(),
  ]);
  historyRuns = Array.isArray(hist?.runs) ? hist.runs : [];
  coverage = cov;
  agentLogs = logs;
}

/** @param {{ resetSettingsDraft?: boolean }} [opts] */
async function refreshAllData(opts = {}) {
  const [st, cfgBundle, bList, watchSt] = await Promise.all([
    fetchState(),
    fetchConfigBundle(),
    fetchBrowserEngines(),
    fetchWatchStatus(),
  ]);
  if (st && !st.error) {
    state = st;
  } else if (!state) {
    showToast(st?.error || "Failed to load workspace state.", "fail", { key: "boot" });
    return;
  }

  configData = cfgBundle?.config || state?.config || null;
  if (cfgBundle?.live_auth) {
    liveAuthStatus = cfgBundle.live_auth;
  }
  if (opts.resetSettingsDraft || activeView !== "settings") {
    settingsDraft = configData ? structuredClone(configData) : null;
  }
  availableRuntimes = Array.isArray(cfgBundle?.available_runtimes) ? cfgBundle.available_runtimes : [];
  browsers = bList;
  watchEnabled = Boolean(watchSt?.enabled);
  syncWatchBaseline(watchSt);
  if (watchEnabled) {
    startWatchPolling();
  } else {
    stopWatchPolling();
  }

  const availBrowser = browsers.find((b) => b.available);
  if (availBrowser && !browsers.some((b) => b.id === selectedBrowser && b.available)) {
    selectedBrowser = availBrowser.id;
  }

  await refreshSecondaryData();
  updateTopbarAndRailCounts();
  renderRailItems();
  renderPreservingDetails(elViewRoot, () => renderMainView());
}

// ============================================================================
// Static DOM Event Wiring
// ============================================================================

document.getElementById("btn-toggle-rail")?.addEventListener("click", () => {
  const collapsed = elShell.classList.toggle("rail-collapsed");
  document.getElementById("btn-toggle-rail")?.setAttribute("aria-expanded", collapsed ? "false" : "true");
});

document.getElementById("brand-home")?.addEventListener("click", (e) => {
  e.preventDefault();
  navigateTo("overview");
});

document.querySelectorAll(".rail-link").forEach((btn) => {
  btn.addEventListener("click", () => {
    const view = btn.getAttribute("data-view") || "overview";
    navigateTo(view);
  });
});

elRailSearch.addEventListener("input", () => {
  railSearch = elRailSearch.value;
  renderRailItems();
});

elBtnRunAll.addEventListener("click", () => triggerFullVerify({}));
elBtnRunFailed.addEventListener("click", () => triggerFullVerify({ mode: "failed" }));

elBtnReanalyze?.addEventListener("click", async () => {
  if (rescanBusy) return;
  rescanBusy = true;
  elBtnReanalyze.disabled = true;
  showToast("Rescanning project…", "neutral", { key: "rescan", sticky: true });
  try {
    const res = await reanalyzeProject();
    if (res.ok) {
      await refreshAllData();
      showToast("Project rescanned.", "pass", { key: "rescan" });
    } else {
      showToast(res.data?.error || "Rescan failed", "fail", { key: "rescan" });
    }
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    showToast(`Rescan failed: ${msg}`, "fail", { key: "rescan" });
  } finally {
    rescanBusy = false;
    elBtnReanalyze.disabled = false;
  }
});

elBtnWatch.addEventListener("click", async () => {
  elBtnWatch.disabled = true;
  try {
    const res = await toggleWatch(!watchEnabled);
    if (res?.error) {
      showToast(`Watch toggle failed: ${res.error}`, "fail", { key: "watch" });
      return;
    }
    watchEnabled = Boolean(res?.enabled);
    syncWatchBaseline(res);
    if (watchEnabled) {
      startWatchPolling();
    } else {
      stopWatchPolling();
    }
    updateTopbarAndRailCounts();
    showToast(
      watchEnabled ? "Watch mode active — monitoring project files." : "Watch mode stopped.",
      watchEnabled ? "pass" : "neutral",
      { key: "watch" }
    );
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    showToast(`Watch toggle failed: ${msg}`, "fail", { key: "watch" });
  } finally {
    elBtnWatch.disabled = false;
  }
});

document.getElementById("sandbox-mode")?.addEventListener("change", (e) => {
  sandboxMode = /** @type {HTMLSelectElement} */ (e.target).value;
  elSandboxIframe.contentWindow?.postMessage({ target: "yanluo-sandbox", cmd: "set_mode", mode: sandboxMode }, "*");
});

document.getElementById("sandbox-locale")?.addEventListener("change", (e) => {
  const locale = /** @type {HTMLSelectElement} */ (e.target).value;
  elSandboxIframe.contentWindow?.postMessage({ target: "yanluo-sandbox", cmd: "set_locale", locale }, "*");
});

document.getElementById("btn-sandbox-reset")?.addEventListener("click", () => {
  elInterceptGate.classList.add("hidden");
  elSandboxIframe.contentWindow?.postMessage({ target: "yanluo-sandbox", cmd: "reset" }, "*");
});

// Sandbox runtime state, Effect Intercept Gate & open_page_route messages
window.addEventListener("message", (ev) => {
  if (!elSandboxIframe.contentWindow || ev.source !== elSandboxIframe.contentWindow) return;
  const msg = ev.data;
  if (!msg || typeof msg !== "object" || msg.source !== "yanluo-sandbox") return;

  if (msg.type === "open_page_route") {
    const rawRoute = typeof msg.route === "string" ? msg.route.trim() : "";
    const pages = Array.isArray(state?.spec?.pages) ? state.spec.pages : [];
    const matched = findMatchingPage(pages, rawRoute);
    if (matched?.route) {
      navigateTo("pages", matched.route);
    } else {
      showToast(
        rawRoute
          ? `No matching page found in Workbench for route "${rawRoute}".`
          : "No matching page found in Workbench for this route.",
        "neutral",
        { key: "sandbox-nav" }
      );
    }
    return;
  }

  if (msg.type === "state" && msg.snapshot) {
    lastSandboxSnapshot = msg.snapshot;
    const routeEl = document.getElementById("sandbox-route");
    if (routeEl && msg.snapshot.route) routeEl.textContent = msg.snapshot.route;

    // Sync user's chosen sandbox mode on initial boot
    if (msg.snapshot.mode && msg.snapshot.mode !== sandboxMode) {
      elSandboxIframe.contentWindow?.postMessage({ target: "yanluo-sandbox", cmd: "set_mode", mode: sandboxMode }, "*");
    }

    const pending = msg.snapshot.pendingIntercept;
    if (pending) {
      elGateCall.textContent = `${pending.effectName || "effect"}(${JSON.stringify(pending.args || [])})`;
      const outcomes =
        Array.isArray(pending.outcomes) && pending.outcomes.length
          ? pending.outcomes
          : [
              { name: "ok", symbolic_payload: { _yanluoHttp: { status: 200, body: { ok: true, status: "ok" } } } },
              { name: "error", symbolic_payload: { _yanluoHttp: { status: 400, body: { error: "Simulated error" } } } },
              { name: "network_error", symbolic_payload: { _yanluoHttp: { networkError: true } } },
            ];
      elGateButtons.innerHTML = outcomes
        .map((o) => `<button type="button" class="btn btn-sm" data-outcome="${esc(o.name)}">${esc(o.name)}</button>`)
        .join("");
      elGateButtons.querySelectorAll("[data-outcome]").forEach((btn) => {
        btn.addEventListener("click", () => {
          const name = btn.getAttribute("data-outcome");
          const chosen = outcomes.find((o) => o.name === name) || { name };
          elSandboxIframe.contentWindow?.postMessage(
            {
              target: "yanluo-sandbox",
              cmd: "resolve_pending",
              outcome: chosen.name,
              payload: chosen.symbolic_payload,
            },
            "*"
          );
          elInterceptGate.classList.add("hidden");
        });
      });
      elInterceptGate.classList.remove("hidden");
    } else {
      elInterceptGate.classList.add("hidden");
    }

    renderSandboxEffectsPanel();
  }
});

// ============================================================================
// Boot
// ============================================================================

if (window.innerWidth <= 860) {
  elShell.classList.add("rail-collapsed");
  document.getElementById("btn-toggle-rail")?.setAttribute("aria-expanded", "false");
}
readInitialUrl();
refreshAllData().then(async () => {
  try {
    const vSt = await fetchVerifyStatus();
    if (vSt?.job?.running) {
      verifyJob = vSt.job;
      updateTopbarAndRailCounts();
      if (activeView === "overview") renderPreservingDetails(elViewRoot, () => renderMainView());
      pollVerifyStatus();
    } else if (vSt?.job?.error) {
      verifyJob = vSt.job;
      updateTopbarAndRailCounts();
      if (activeView === "overview") renderPreservingDetails(elViewRoot, () => renderMainView());
    }
  } catch {
    // Non-fatal on initial boot
  }
});
