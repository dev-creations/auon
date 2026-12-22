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
} from "./modules/api.js";
import {
  esc,
  classifyBrowserItem,
  resolveRoutePath,
  extractBrowserResults,
  extractApiResults,
} from "./modules/formatters.js";
import { computeHealthSummary, renderOverview } from "./modules/overview.js";
import {
  renderFlowDetail,
  renderPageDetail,
  renderApiDetail,
  renderLogicView,
} from "./modules/check-detail.js";
import { renderDocsView } from "./modules/docs-view.js";
import { renderSettingsView } from "./modules/settings-view.js";

/** @type {any} */
let state = null;
/** @type {any} */
let configData = null;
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

let activeView = "overview";
let activeItemId = "";
let railSearch = "";
let selectedAccount = "guest";
let selectedBrowser = "chromium";
let selectedApiMethod = "GET";
let apiBusy = false;
let docsQuery = "";
let docsDomain = "All";
let settingsTab = "runtime";
let settingsSaving = false;
let watchEnabled = false;
let verifyPollTimer = 0;
let browserPollTimer = 0;
let sandboxMode = "auto";
/** @type {any} */
let lastSandboxSnapshot = null;
/** @type {any} */
let activeSandboxComp = null;

// DOM refs
const elShell = /** @type {HTMLElement} */ (document.getElementById("shell"));
const elProjectName = /** @type {HTMLElement} */ (document.getElementById("project-name"));
const elRuntimePill = /** @type {HTMLElement} */ (document.getElementById("runtime-pill"));
const elToast = /** @type {HTMLElement} */ (document.getElementById("toast-bar"));
const elViewRoot = /** @type {HTMLElement} */ (document.getElementById("view-root"));
const elSandboxView = /** @type {HTMLElement} */ (document.getElementById("sandbox-view"));
const elRailListSection = /** @type {HTMLElement} */ (document.getElementById("rail-list-section"));
const elRailSearch = /** @type {HTMLInputElement} */ (document.getElementById("rail-search"));
const elRailItems = /** @type {HTMLElement} */ (document.getElementById("rail-items"));
const elBtnRunAll = /** @type {HTMLButtonElement} */ (document.getElementById("btn-run-all"));
const elBtnRunAllLabel = /** @type {HTMLElement} */ (document.getElementById("btn-run-all-label"));
const elBtnRunFailed = /** @type {HTMLButtonElement} */ (document.getElementById("btn-run-failed"));
const elBtnWatch = /** @type {HTMLButtonElement} */ (document.getElementById("btn-watch-toggle"));
const elWatchDot = /** @type {HTMLElement} */ (document.getElementById("watch-dot"));
const elWatchLabel = /** @type {HTMLElement} */ (document.getElementById("watch-label"));
const elSandboxIframe = /** @type {HTMLIFrameElement} */ (document.getElementById("sandbox-iframe"));
const elInterceptGate = /** @type {HTMLElement} */ (document.getElementById("intercept-gate"));
const elGateCall = /** @type {HTMLElement} */ (document.getElementById("gate-call"));
const elGateButtons = /** @type {HTMLElement} */ (document.getElementById("gate-buttons"));

/** @param {string} msg @param {"neutral"|"pass"|"fail"} [tone] */
function showToast(msg, tone = "neutral") {
  elToast.className = `toast-bar ${tone === "pass" ? "toast-pass" : tone === "fail" ? "toast-fail" : ""}`;
  elToast.innerHTML = `<span>${esc(msg)}</span><button type="button" class="btn btn-sm btn-quiet" id="toast-close">Dismiss</button>`;
  elToast.classList.remove("hidden");
  elToast.querySelector("#toast-close")?.addEventListener("click", () => elToast.classList.add("hidden"));
  window.setTimeout(() => elToast.classList.add("hidden"), 5500);
}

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
  if (ovDot) {
    ovDot.className = `status-dot ${h.totalFailed > 0 ? "dot-fail" : h.totalWarn > 0 ? "dot-warn" : h.totalChecked > 0 ? "dot-pass" : "dot-idle"}`;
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
      return {
        id: s.id,
        title: s.title,
        sub: s.target || "/",
        group: s.feature || "General",
        status: r ? classifyBrowserItem(r) : "idle",
        raw: s,
      };
    });
  }
  if (activeView === "pages") {
    const resMap = new Map(extractBrowserResults(state).pages.map((r) => [r.route_pattern || r.route, r]));
    return (spec.pages || []).map((p) => {
      const r = resMap.get(p.route);
      const seg = p.route.split("/").filter(Boolean)[0] || "Root";
      return {
        id: p.route,
        title: p.route,
        sub: p.file_path || "",
        group: seg.startsWith("[") ? "Localized" : seg,
        status: r ? classifyBrowserItem(r) : "idle",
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
      return {
        id: a.route,
        title: a.route,
        sub: `${(a.methods || ["GET"]).join(", ")}${a.requires_auth ? " · auth" : ""}`,
        group: a.requires_auth ? "Protected" : "Public",
        status,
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
    ? items.filter((it) => `${it.title} ${it.sub} ${it.group}`.toLowerCase().includes(q))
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
      html.push(`
        <button type="button" class="rail-item ${it.id === activeItemId ? "active" : ""}" data-rail-id="${esc(it.id)}">
          <div class="rail-item-copy">
            <span class="rail-item-title">${esc(it.title)}</span>
            <span class="rail-item-sub">${esc(it.sub)}</span>
          </div>
          <span class="status-dot ${dot}" aria-hidden="true"></span>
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

function renderMainView() {
  if (!state) return;

  const isSandbox = activeView === "components";
  elViewRoot.classList.toggle("hidden", isSandbox);
  elSandboxView.classList.toggle("hidden", !isSandbox);

  if (activeView === "overview") {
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
    const lastResult = extractBrowserResults(state).stories.find((r) => (r.id || r.story_id) === story?.id) || null;
    const liveJob = story ? liveBrowserJobs[`story:${story.id}`] || null : null;
    renderFlowDetail(elViewRoot, {
      story,
      lastResult,
      liveJob,
      accounts: getAccounts(),
      selectedAccount: story?.role && getAccounts().some((a) => a.id === story.role) ? story.role : selectedAccount,
      browsers,
      selectedBrowser,
      baseUrl: getBaseUrl(),
      onAccountChange: (id) => { selectedAccount = id; },
      onBrowserChange: (id) => { selectedBrowser = id; },
      onRunFlow: (st) => triggerSingleBrowserRun({ key: `story:${st.id}`, story: st }),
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
      accounts: getAccounts(),
      selectedAccount,
      browsers,
      selectedBrowser,
      baseUrl: getBaseUrl(),
      routeParams: getRouteParams(),
      onAccountChange: (id) => { selectedAccount = id; },
      onBrowserChange: (id) => { selectedBrowser = id; },
      onRunPage: (pg, resolved) => triggerSingleBrowserRun({ key: `page:${pg.route}`, route: resolved, routePattern: pg.route }),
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
      busy: apiBusy,
      accounts: getAccounts(),
      selectedAccount,
      selectedMethod: selectedApiMethod,
      onAccountChange: (id) => { selectedAccount = id; },
      onMethodChange: (m) => {
        selectedApiMethod = m;
        renderMainView();
      },
      onVerifyRoute: () => {},
      onSendRequest: async (routeObj, method, bodyText) => {
        apiBusy = true;
        renderMainView();
        const resolved = resolveRoutePath(routeObj.route, getRouteParams());
        const resp = await invokeApiRoute({
          route: resolved,
          method,
          mode: getApiMode(),
          account_id: selectedAccount,
          base_url: getBaseUrl(),
          body: bodyText && bodyText.trim() ? bodyText : undefined,
        });
        liveApiResponses[routeObj.route] = resp.data;
        apiBusy = false;
        renderMainView();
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
    renderDocsView(elViewRoot, state, {
      query: docsQuery,
      domain: docsDomain,
      onQuery: (q) => {
        docsQuery = q;
        renderMainView();
      },
      onDomain: (d) => {
        docsDomain = d;
        renderMainView();
      },
      onJumpStory: (id) => navigateTo("flows", id),
    });
    return;
  }

  if (activeView === "settings") {
    renderSettingsView(elViewRoot, {
      state,
      config: configData || state.config,
      availableRuntimes,
      browsers,
      agentLogs,
      activeTab: settingsTab,
      saving: settingsSaving,
      onTabChange: (tab) => {
        settingsTab = tab;
        renderMainView();
      },
      onSaveConfig: async (nextCfg) => {
        settingsSaving = true;
        renderMainView();
        const res = await postYanluoConfig(nextCfg);
        settingsSaving = false;
        if (res.ok) {
          configData = res.data?.config || nextCfg;
          showToast("Saved yanluo.config.json", "pass");
          await refreshAllData();
        } else {
          showToast(`Failed to save config: ${res.data?.error || "Unknown error"}`, "fail");
          renderMainView();
        }
      },
      onSaveSnapshot: async () => {
        const res = await saveSnapshot();
        if (res.ok) {
          showToast("Updated yanluo.snapshot.json", "pass");
          await refreshAllData();
        } else {
          showToast(`Snapshot failed: ${res.data?.error || "Unknown error"}`, "fail");
        }
      },
    });
  }
}

/** @param {any} comp */
async function loadSandboxComponent(comp) {
  activeSandboxComp = comp;
  lastSandboxSnapshot = null;
  elInterceptGate.classList.add("hidden");
  const statusEl = document.getElementById("sandbox-status");
  if (statusEl) statusEl.textContent = "Building sandbox…";
  const res = await selectSandboxComponent(comp.name, comp.module_path || "");
  if (res.ok) {
    elSandboxIframe.src = `/sandbox/frame.html?v=${Date.now()}`;
    if (statusEl) statusEl.textContent = "Ready";
  } else if (statusEl) {
    statusEl.textContent = "Unavailable";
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
      showToast(`Preselected "${out}" for ${eff} — click Reset to replay`, "pass");
    });
  });
}

/** @param {string} view @param {string} [id] */
function navigateTo(view, id = "") {
  activeView = view;
  activeItemId = id;
  railSearch = "";
  elRailSearch.value = "";
  if (window.innerWidth <= 860 && ["overview", "docs", "settings", "logic"].includes(view)) {
    elShell.classList.add("rail-collapsed");
    document.getElementById("btn-toggle-rail")?.setAttribute("aria-expanded", "false");
  }
  syncUrl();
  updateTopbarAndRailCounts();
  renderRailItems();
  renderMainView();
}

/** @param {Record<string, any>} payload */
async function triggerFullVerify(payload) {
  const res = await startVerify(payload);
  if (res.data?.noop) {
    showToast(res.data.message || "Nothing to re-run.", "pass");
    return;
  }
  if (!res.ok) {
    showToast(res.data?.error || "Failed to start verification", "fail");
    return;
  }
  verifyJob = res.data?.job || { running: true };
  updateTopbarAndRailCounts();
  renderMainView();
  pollVerifyStatus();
}

function pollVerifyStatus() {
  window.clearTimeout(verifyPollTimer);
  verifyPollTimer = window.setTimeout(async () => {
    const st = await fetchVerifyStatus();
    verifyJob = st?.job || { running: false };
    if (verifyJob.running) {
      updateTopbarAndRailCounts();
      if (activeView === "overview") renderMainView();
      pollVerifyStatus();
    } else {
      if (st?.state) state = st.state;
      await refreshSecondaryData();
      updateTopbarAndRailCounts();
      renderRailItems();
      renderMainView();
      const h = computeHealthSummary(state);
      showToast(
        h.totalFailed > 0
          ? `Verification finished with ${h.totalFailed} failure${h.totalFailed === 1 ? "" : "s"}.`
          : `All ${h.totalPassed} checks passed.`,
        h.totalFailed > 0 ? "fail" : "pass"
      );
    }
  }, 650);
}

/** @param {{ key: string, route?: string, routePattern?: string, story?: any }} req */
async function triggerSingleBrowserRun(req) {
  const payload = {
    base_url: getBaseUrl(),
    account_id: req.story?.role || selectedAccount,
    browser: selectedBrowser,
    route: req.story ? req.story.target || "/" : req.route || "/",
    route_pattern: req.story ? req.story.target || "/" : req.routePattern || req.route || "/",
    story_id: req.story?.id || undefined,
    story: req.story || undefined,
    headless: true,
  };
  const res = await startBrowserRun(payload);
  if (!res.ok || !res.data?.job?.job_id) {
    showToast(res.data?.error || "Failed to launch browser check", "fail");
    return;
  }
  liveBrowserJobs[req.key] = res.data.job;
  renderMainView();
  pollSingleBrowserJob(req.key, res.data.job.job_id);
}

/** @param {string} key @param {string} jobId */
function pollSingleBrowserJob(key, jobId) {
  window.clearTimeout(browserPollTimer);
  browserPollTimer = window.setTimeout(async () => {
    const data = await fetchBrowserRunStatus(jobId);
    if (!data?.job) return;
    liveBrowserJobs[key] = data.job;
    renderMainView();
    if (data.job.running) {
      pollSingleBrowserJob(key, jobId);
    } else {
      await refreshAllData();
    }
  }, 500);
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

async function refreshAllData() {
  const [st, cfgBundle, bList, watchSt] = await Promise.all([
    fetchState(),
    fetchConfigBundle(),
    fetchBrowserEngines(),
    fetchWatchStatus(),
  ]);
  state = st;
  configData = cfgBundle?.config || st?.config || null;
  availableRuntimes = Array.isArray(cfgBundle?.available_runtimes) ? cfgBundle.available_runtimes : [];
  browsers = bList;
  watchEnabled = Boolean(watchSt?.enabled);

  const availBrowser = browsers.find((b) => b.available);
  if (availBrowser && !browsers.some((b) => b.id === selectedBrowser && b.available)) {
    selectedBrowser = availBrowser.id;
  }

  await refreshSecondaryData();
  updateTopbarAndRailCounts();
  renderRailItems();
  renderMainView();
}

// Wire static DOM events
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

document.getElementById("btn-reanalyze")?.addEventListener("click", async () => {
  showToast("Rescanning project…");
  const res = await reanalyzeProject();
  if (res.ok) {
    await refreshAllData();
    showToast("Project rescanned", "pass");
  } else {
    showToast(res.data?.error || "Rescan failed", "fail");
  }
});

elBtnWatch.addEventListener("click", async () => {
  const res = await toggleWatch(!watchEnabled);
  watchEnabled = Boolean(res?.enabled);
  updateTopbarAndRailCounts();
  showToast(watchEnabled ? "Watch mode active" : "Watch mode stopped");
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

// Sandbox runtime state & Effect Intercept Gate messages
window.addEventListener("message", (ev) => {
  if (!elSandboxIframe.contentWindow || ev.source !== elSandboxIframe.contentWindow) return;
  const msg = ev.data;
  if (!msg || typeof msg !== "object" || msg.source !== "yanluo-sandbox") return;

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

// Boot
if (window.innerWidth <= 860) {
  elShell.classList.add("rail-collapsed");
  document.getElementById("btn-toggle-rail")?.setAttribute("aria-expanded", "false");
}
readInitialUrl();
refreshAllData().then(async () => {
  const vSt = await fetchVerifyStatus();
  if (vSt?.job?.running) {
    verifyJob = vSt.job;
    updateTopbarAndRailCounts();
    renderMainView();
    pollVerifyStatus();
  }
});
