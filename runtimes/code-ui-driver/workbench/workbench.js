import {
  escapeHtml,
  safeDecode,
  formatStoryStepLabel,
  formatCleanupStepLabel,
  renderCheckItemHtml,
} from "./modules/formatters.js";
import { fetchBrowserEngines, fetchLatestAgentLogs } from "./modules/api.js";
import { renderLivingDocsView } from "./modules/docs-view.js";

const iframe = document.getElementById("sandbox-iframe");
const elBenchLayout = document.getElementById("bench-layout");
const elStageBar = document.getElementById("stage-bar");
const elProjectName = document.getElementById("project-name");
const elBadgeSpec = document.getElementById("badge-spec");
const elBadgeStatic = document.getElementById("badge-static");
const elBadgeSnap = document.getElementById("badge-snap");
const elBadgeVerify = document.getElementById("badge-verify");
const elBadgeDocsCount = document.getElementById("badge-docs-count");
const elSettingsAttentionBadge = document.getElementById("settings-attention-badge");

const elSubnavVeCore = document.getElementById("subnav-ve-core");
const elSubnavHttpApi = document.getElementById("subnav-http-api");
const elSubnavBrowser = document.getElementById("subnav-browser");
const elExplorerQuickRow = document.getElementById("explorer-quick-row");
const elExplorerSearch = document.getElementById("explorer-search");
const elExplorerList = document.getElementById("explorer-list");
const elCompSubfilters = document.getElementById("comp-subfilters");
const elCountStories = document.getElementById("count-stories");
const elCountComponents = document.getElementById("count-components");
const elCountPages = document.getElementById("count-pages");
const elCountApis = document.getElementById("count-apis");
const elCountBrowserPages = document.getElementById("count-browser-pages");
const elCountBrowserStories = document.getElementById("count-browser-stories");
const elCountCompAll = document.getElementById("count-comp-all");
const elCountCompVerified = document.getElementById("count-comp-verified");
const elCountCompInteractive = document.getElementById("count-comp-interactive");

const elActiveEntryBadge = document.getElementById("active-entry-badge");
const elCurrentRoute = document.getElementById("current-route");
const elRouteTabs = document.getElementById("route-tabs");
const elLocaleSelect = document.getElementById("locale-select");
const elSyncDot = document.getElementById("stage-sync-indicator");
const elStageBanner = document.getElementById("stage-banner");
const elStageLoader = document.getElementById("stage-loader");
const elStageLoaderTitle = document.getElementById("stage-loader-title");
const elStageLoaderSub = document.getElementById("stage-loader-sub");
const elGate = document.getElementById("intercept-gate");
const elGateCall = document.getElementById("gate-call");
const elGateButtons = document.getElementById("gate-buttons");

const elActiveCompSummary = document.getElementById("active-comp-summary");
const elStoryRunnerCard = document.getElementById("story-runner-card");
const elStoryCardTitle = document.getElementById("story-card-title");
const elStoryCardMeta = document.getElementById("story-card-meta");
const elStoryStepsList = document.getElementById("story-steps-list");
const btnPlayStory = document.getElementById("btn-play-story");
const elShortcutsBlock = document.getElementById("shortcuts-block");
const elClientShortcuts = document.getElementById("client-shortcuts");
const elEffectBranches = document.getElementById("effect-branches");
const elChkScopeActive = document.getElementById("chk-scope-active");

const elDiagnosticsBox = document.getElementById("diagnostics-box");
const elSettingsDiagnosticsBox = document.getElementById("settings-diagnostics-box");
const elVerifyResults = document.getElementById("verify-results");
const elVerifySummary = document.getElementById("verify-summary");

const elPropsSection = document.getElementById("props-section");
const elPropsEditor = document.getElementById("props-editor");
const elEnvSearch = document.getElementById("env-search");
const elEnvGroups = document.getElementById("env-groups");
const elEnvDirtyHint = document.getElementById("env-dirty-hint");
const elEnvNewKey = document.getElementById("env-new-key");
const elEnvNewVal = document.getElementById("env-new-val");

const elTraceMeta = document.getElementById("trace-meta");
const elTraceLog = document.getElementById("trace-log");

const elTabCountBranches = document.getElementById("tab-count-branches");
const elTabCountProps = document.getElementById("tab-count-props");
const elTabCountOracles = document.getElementById("tab-count-oracles");
const elTabCountTrace = document.getElementById("tab-count-trace");
const elSettingsRuntimeBadge = document.getElementById("settings-runtime-badge");
const elSettingsEnginesCount = document.getElementById("settings-engines-count");
const elSettingsAuthCount = document.getElementById("settings-auth-count");
const elSettingsEnvCount = document.getElementById("settings-env-count");
const elSettingsSnapDot = document.getElementById("settings-snap-dot");

const btnToggleExplorer = document.getElementById("btn-toggle-explorer");
const btnToggleInspector = document.getElementById("btn-toggle-inspector");
const btnMountHome = document.getElementById("btn-mount-home");
const btnMountVerified = document.getElementById("btn-mount-verified");
const elExplorerApiModePill = document.getElementById("explorer-api-mode-pill");
const btnExplorerApiSettings = document.getElementById("btn-explorer-api-settings");
const elExplorerBrowserModePill = document.getElementById("explorer-browser-mode-pill");
const btnExplorerBrowserSettings = document.getElementById("btn-explorer-browser-settings");
const btnPropsOpenEnv = document.getElementById("btn-props-open-env");
const elSettingsView = document.getElementById("settings-view");
const elSettingsRuntimeBody = document.getElementById("settings-runtime-body");
const elSettingsEnginesBody = document.getElementById("settings-engines-body");
const elSettingsAuthBody = document.getElementById("settings-auth-body");
const btnPluginsSave = document.getElementById("btn-plugins-save");
const btnSettingsClose = document.getElementById("btn-settings-close");
const btnStatusRunCore = document.getElementById("btn-status-run-core");
const btnStatusRunFailed = document.getElementById("btn-status-run-failed");
const btnStatusRunApi = document.getElementById("btn-status-run-api");
const btnStatusRunBrowser = document.getElementById("btn-status-run-browser");
const btnStatusOpenSettings = document.getElementById("btn-status-open-settings");
const elStatusView = document.getElementById("status-view");
const elDocsView = document.getElementById("docs-view");
const elDocsSubtitle = document.getElementById("docs-view-subtitle");
const elDocsSearch = document.getElementById("docs-search");
const elDocsDomainChips = document.getElementById("docs-domain-chips");
const elDocsBody = document.getElementById("docs-body");
const btnDocsExportMd = document.getElementById("btn-docs-export-md");
const btnDocsExportHtml = document.getElementById("btn-docs-export-html");
const elStatusSubtitle = document.getElementById("status-view-subtitle");
const elStatusRunningBar = document.getElementById("status-running-bar");
const elStatusRunningTitle = document.getElementById("status-running-title");
const elStatusRunningDetail = document.getElementById("status-running-detail");
const elStatusRunningTimer = document.getElementById("status-running-timer");
const elStatusProgressFill = document.getElementById("status-progress-fill");
const elStatusPhasePills = document.getElementById("status-phase-pills");
const elStatusKpis = document.getElementById("status-kpis");
const elStatusList = document.getElementById("status-list");
const elStatusSearch = document.getElementById("status-search");
const elStatusStateChips = document.getElementById("status-state-chips");
const elStCountCoverage = document.getElementById("st-count-coverage");
const elStCountComponents = document.getElementById("st-count-components");
const elStCountPages = document.getElementById("st-count-pages");
const elStCountStories = document.getElementById("st-count-stories");
const elStCountLogic = document.getElementById("st-count-logic");
const elStCountApis = document.getElementById("st-count-apis");
const elStCountBrowser = document.getElementById("st-count-browser");
const elStCountHistory = document.getElementById("st-count-history");
const btnWatchToggle = document.getElementById("btn-watch-toggle");
const elWatchBtnLabel = document.getElementById("watch-btn-label");
const elApiView = document.getElementById("api-view");
const elApiViewMethods = document.getElementById("api-view-methods");
const elApiViewRoute = document.getElementById("api-view-route");
const elApiViewFile = document.getElementById("api-view-file");
const elApiViewBody = document.getElementById("api-view-body");
const btnApiVerifyOne = document.getElementById("btn-api-verify-one");
const btnApiOpenStatus = document.getElementById("btn-api-open-status");
const elBrowserView = document.getElementById("browser-view");
const elBrowserViewBadges = document.getElementById("browser-view-badges");
const elBrowserViewRoute = document.getElementById("browser-view-route");
const elBrowserViewFile = document.getElementById("browser-view-file");
const elBrowserViewBody = document.getElementById("browser-view-body");
const btnBrowserRunSuite = document.getElementById("btn-browser-run-suite");
const btnBrowserOpenStatus = document.getElementById("btn-browser-open-status");
const btnStatusRun = document.getElementById("btn-status-run");
const btnModePause = document.getElementById("mode-pause");
const btnModePreselect = document.getElementById("mode-preselect");
const btnReset = document.getElementById("btn-reset");
const btnReanalyze = document.getElementById("btn-reanalyze");
const btnSnapshot = document.getElementById("btn-snapshot");
const btnVerifyAll = document.getElementById("btn-verify-all");
const btnVerifyPanel = document.getElementById("btn-verify-panel");
const btnEnvAdd = document.getElementById("btn-env-add");
const btnEnvReset = document.getElementById("btn-env-reset");
const btnEnvApply = document.getElementById("btn-env-apply");
const btnTraceExport = document.getElementById("btn-trace-export");

let engineState = null;
let sandboxSnapshot = null;
let currentMode = "pause";
let activeGlobalView = "workbench"; // "workbench" | "status" | "docs" | "settings"
let activeDocsDomain = "all";
let activeSettingsTab = "runtime"; // "runtime" | "engines" | "auth" | "env" | "snapshot"
let activeEngineTab = "ve-core"; // "ve-core" | "http-api" | "browser"
let activeBrowserSubTab = "pages"; // "pages" | "stories"
let activeExplorerFilter = "pages"; // "pages" | "components"
let activeComponentSubFilter = "all"; // "all" | "verified" | "interactive"
const collapsedGroups = new Set(); // tracks ONLY groups the user explicitly collapsed
let statusViewOpen = false;
let settingsViewOpen = false;
let projectConfig = null; // Editable AuonProjectConfig loaded from auon.config.json
let availableBrowserEngines = []; // Loaded from GET /api/browser/engines
let latestAgentLogs = null; // Loaded from GET /api/logs/latest
let pluginsSaveMsg = "";
let activeApiRoute = null; // ApiRouteSpec currently inspected in #api-view
let lastVisitedApiRoute = null;
let activeBrowserTarget = null; // PageRoute currently inspected in #browser-view
let lastVisitedBrowserTarget = null;
let browserRunResults = {}; // key -> last real Chromium result
let browserLiveJobs = {}; // key -> active streaming live job
let browserLivePollHandles = {}; // key -> timeout handle
let browserNetFilter = "all"; // "all" | "app" | "errors"
let browserRunnerDrafts = {}; // key -> { baseUrl, route, accountId, device, headed }
let discoveredBrowserRoutes = {}; // routePattern -> real discovered URL (e.g. CUID/slug)
let apiInvokeResults = {}; // file_path -> last live invoke response
let apiTesterDrafts = {}; // file_path -> { mode, baseUrl, method, session, cookie, url, body }
let apiLiveBaseUrl = "http://localhost:3000";
let apiLiveCookie = "";
let liveAuthStatus = { accounts: [], sessions: {}, auth_plugins: [], active_auth_plugin: "better-auth" };
let liveLoginAccountOpen = null; // accountId whose inline manual login form is open
let liveLoginMessage = "";
let activeStatusTab = "components"; // "coverage" | "components" | "pages" | "stories" | "logic" | "apis" | "browser" | "history"
let activeStatusFilter = "all"; // "all" | "verified" | "failed" | "uncovered"
let activeCoverageGapFilter = "all"; // "all" | "high" | "medium" | "low"
let historyOverview = null;
let viewingHistoricalRun = null; // { id, created_at_ms, prevReports } when inspecting a past run
let watchStatus = null;
let watchPollHandle = null;
let lastSeenWatchTriggers = 0;
let verificationRunning = false;
let verifyTimerHandle = null;
let verifyPollHandle = null;
let lastVerifyElapsedSec = null;
let activeStory = null;
let storyStepStates = {}; // stepIndex -> { status, detail }
let autoPlayStoryAfterLoad = false;
let pendingNav = null; // { kind: "story"|"component"|"page", id?, name?, filePath?, route?, badge? }
let navSeq = 0;
let activeNavAbort = null;
let activeInspectorTab = "branches"; // "branches" | "props" | "oracles" | "trace"
let activeTraceFilter = "all"; // "all" | "effect" | "route" | "error"
let envDraft = {}; // key -> string (live editable draft before Apply)
let envDirty = false;
let customEnvKeys = [];
const customPayloads = {}; // key: `${effectName}:${outcomeName}` -> payload object
const preselectedBranch = {}; // key: effectName -> outcomeName
let restoringFromUrl = false;

function buildPermalinkFromParams(paramsObj) {
  const qs = new URLSearchParams();
  for (const [k, v] of Object.entries(paramsObj || {})) {
    if (v !== undefined && v !== null && String(v) !== "") {
      qs.set(k, String(v));
    }
  }
  const s = qs.toString();
  return s ? `/?${s}` : "/";
}

function buildPermalinkForItem(it) {
  if (!it) return "/";
  if (it.kind === "browser_page") {
    return buildPermalinkFromParams({ engine: "browser", page: it.raw?.route || it.name });
  }
  if (it.kind === "browser_story") {
    return buildPermalinkFromParams({ engine: "browser", story: it.raw?.id || it.id });
  }
  if (it.kind === "api") {
    return buildPermalinkFromParams({ engine: "http-api", route: it.raw?.route || it.name });
  }
  if (it.kind === "story") {
    return buildPermalinkFromParams({ engine: "ve-core", story: it.raw?.id || it.id });
  }
  if (it.kind === "page") {
    return buildPermalinkFromParams({ engine: "ve-core", page: it.raw?.route || it.name });
  }
  if (it.kind === "component") {
    return buildPermalinkFromParams({ engine: "ve-core", component: it.name, file: it.path });
  }
  return "/";
}

function computeCurrentPermalink() {
  if (activeGlobalView === "status") {
    return {
      url: buildPermalinkFromParams({ view: "status", tab: activeStatusTab || "components" }),
      title: `Status (${activeStatusTab}) · Auon`,
    };
  }
  if (activeGlobalView === "docs") {
    return {
      url: buildPermalinkFromParams({ view: "docs" }),
      title: `Doku · Auon`,
    };
  }
  if (activeGlobalView === "settings") {
    return {
      url: buildPermalinkFromParams({ view: "settings", tab: activeSettingsTab || "runtime" }),
      title: `Einstellungen (${activeSettingsTab}) · Auon`,
    };
  }
  if (activeBrowserTarget) {
    if (activeBrowserTarget.kind === "story" && activeBrowserTarget.story) {
      return {
        url: buildPermalinkFromParams({ engine: "browser", story: activeBrowserTarget.story.id }),
        title: `Chromium Story: ${activeBrowserTarget.title} · Auon`,
      };
    }
    return {
      url: buildPermalinkFromParams({ engine: "browser", page: activeBrowserTarget.route }),
      title: `Chromium: ${activeBrowserTarget.route} · Auon`,
    };
  }
  if (activeApiRoute) {
    return {
      url: buildPermalinkFromParams({ engine: "http-api", route: activeApiRoute.route }),
      title: `API: ${activeApiRoute.route} · Auon`,
    };
  }
  if (activeStory) {
    return {
      url: buildPermalinkFromParams({ engine: "ve-core", story: activeStory.id }),
      title: `Story: ${activeStory.title} · Auon`,
    };
  }
  const selPage = pendingNav?.kind === "page" ? pendingNav : engineState?.manifest?.selected_page;
  if (selPage?.route) {
    return {
      url: buildPermalinkFromParams({ engine: "ve-core", page: selPage.route }),
      title: `Page: ${selPage.route} · Auon`,
    };
  }
  const compName = pendingNav?.kind === "component" ? pendingNav.name : getActiveComponentEntry()?.name;
  const compFile = pendingNav?.kind === "component" ? pendingNav.filePath : getActiveComponentEntry()?.file_path;
  if (compName) {
    return {
      url: buildPermalinkFromParams({ engine: "ve-core", component: compName, file: compFile || "" }),
      title: `<${compName} /> · Auon`,
    };
  }
  return { url: "/", title: "Auon" };
}

function syncPermalink(mode = "push") {
  if (restoringFromUrl) return;
  try {
    const { url, title } = computeCurrentPermalink();
    if (title) document.title = title;
    const current = window.location.pathname + window.location.search;
    if (current === url) return;
    if (mode === "replace") {
      window.history.replaceState(null, "", url);
    } else {
      window.history.pushState(null, "", url);
    }
  } catch {}
}

function setBrowserSubTab(tabName) {
  activeBrowserSubTab = tabName === "stories" ? "stories" : "pages";
  for (const t of document.querySelectorAll("#subnav-browser .subnav-tab")) {
    const act = t.dataset.browserTab === activeBrowserSubTab;
    t.classList.toggle("active", act);
    t.setAttribute("aria-selected", String(act));
  }
}

async function restoreStateFromPermalink() {
  if (!engineState) return false;
  const qs = new URLSearchParams(window.location.search);
  if ([...qs.keys()].length === 0) return false;

  const view = qs.get("view");
  const engine = qs.get("engine");
  const tab = qs.get("tab");
  const pageParam = qs.get("page");
  const storyParam = qs.get("story");
  const routeParam = qs.get("route");
  const compParam = qs.get("component");
  const fileParam = qs.get("file");

  restoringFromUrl = true;
  try {
    if (view === "status") {
      switchGlobalView("status", { statusTab: tab || "components" });
      return true;
    }
    if (view === "docs") {
      switchGlobalView("docs");
      return true;
    }
    if (view === "settings") {
      switchGlobalView("settings", { settingsTab: tab || "runtime" });
      return true;
    }
    if (engine === "browser") {
      if (storyParam) {
        const st =
          getLiveBrowserStories().find((s) => s.id === storyParam) ||
          (engineState.spec.stories || []).find((s) => s.id === storyParam);
        if (st) {
          setBrowserSubTab("stories");
          openBrowserStoryView(st);
          return true;
        }
      }
      if (pageParam) {
        const pg = (engineState.spec.pages || []).find(
          (p) => p.route === pageParam || p.file_path === pageParam
        );
        if (pg) {
          setBrowserSubTab("pages");
          openBrowserView(pg);
          return true;
        }
      }
      setEngineTab("browser", true);
      return true;
    }
    if (engine === "http-api") {
      if (routeParam) {
        const api = (engineState.spec.api_routes || []).find(
          (a) => a.route === routeParam || a.file_path === routeParam
        );
        if (api) {
          openApiView(api);
          return true;
        }
      }
      setEngineTab("http-api", true);
      return true;
    }
    // Legacy VE Core story permalink -> open directly in Chromium E2E Story runner
    if (storyParam) {
      const st = (engineState.spec.stories || []).find((s) => s.id === storyParam);
      if (st) {
        setBrowserSubTab("stories");
        openBrowserStoryView(st);
        return true;
      }
    }
    if (pageParam) {
      const pg = (engineState.spec.pages || []).find(
        (p) => p.route === pageParam || p.file_path === pageParam
      );
      if (pg) {
        setExplorerFilter("pages");
        await handlePageClick(pg);
        return true;
      }
    }
    if (compParam) {
      setExplorerFilter("components", "all");
      await selectComponentEntry(compParam, fileParam || "");
      return true;
    }
  } finally {
    restoringFromUrl = false;
  }
  return false;
}

function sendSandbox(payload) {
  if (!iframe.contentWindow) return;
  iframe.contentWindow.postMessage({ target: "ve-sandbox", ...payload }, "*");
}

function setPill(el, text, kind) {
  if (!el) return;
  el.textContent = text;
  const baseCls = el.classList.contains("nav-pill") ? "nav-pill" : "pill";
  el.className = `${baseCls} pill-${kind}`;
}

function syncLayoutChrome() {
  // Synchronize Global Topbar tabs (Workbench / Status / Einstellungen)
  for (const tab of document.querySelectorAll(".global-nav-tab")) {
    const isAct = tab.dataset.view === activeGlobalView;
    tab.classList.toggle("active", isAct);
    tab.setAttribute("aria-selected", String(isAct));
  }

  // Right UI-Component Inspector & Sandbox Stage Bar belong ONLY to VE Core Sandbox mode!
  const isFullWidthStage = activeGlobalView !== "workbench" || Boolean(activeApiRoute) || Boolean(activeBrowserTarget);
  if (elBenchLayout) {
    elBenchLayout.classList.toggle("stage-full-width", isFullWidthStage);
  }
  if (elStageBar) {
    elStageBar.classList.toggle("hidden", isFullWidthStage);
  }

  // Strictly enforce single visible overlay
  if (elStatusView) elStatusView.classList.toggle("hidden", activeGlobalView !== "status");
  if (elDocsView) elDocsView.classList.toggle("hidden", activeGlobalView !== "docs");
  if (elSettingsView) elSettingsView.classList.toggle("hidden", activeGlobalView !== "settings");
  if (elApiView) elApiView.classList.toggle("hidden", activeGlobalView !== "workbench" || !activeApiRoute);
  if (elBrowserView) elBrowserView.classList.toggle("hidden", activeGlobalView !== "workbench" || !activeBrowserTarget);
}

function switchGlobalView(view, opts = {}) {
  activeGlobalView = view;
  statusViewOpen = view === "status";
  settingsViewOpen = view === "settings";
  if (view === "status" && opts.statusTab) {
    activeStatusTab = opts.statusTab;
  }
  if (view === "settings") {
    if (!projectConfig && engineState?.config) {
      projectConfig = structuredClone(engineState.config);
    }
    if (opts.settingsTab) {
      activeSettingsTab = opts.settingsTab;
    }
  }
  syncLayoutChrome();
  if (view === "status") {
    renderStatusView();
  } else if (view === "docs") {
    renderDocsView();
  } else if (view === "settings") {
    renderSettingsView();
  } else if (view === "workbench" && activeApiRoute) {
    renderApiView();
  } else if (view === "workbench" && activeBrowserTarget) {
    renderBrowserView();
  }
  syncPermalink("push");
}

function switchSettingsTab(tabName) {
  activeSettingsTab = tabName;
  for (const btn of document.querySelectorAll(".settings-nav-item")) {
    const isAct = btn.dataset.settingsTab === tabName;
    btn.classList.toggle("active", isAct);
    btn.setAttribute("aria-selected", String(isAct));
  }
  for (const panel of document.querySelectorAll(".settings-panel")) {
    panel.classList.toggle("active", panel.id === `settings-panel-${tabName}`);
  }
  if (btnPluginsSave) {
    btnPluginsSave.classList.toggle("hidden", tabName !== "runtime" && tabName !== "engines" && tabName !== "auth");
  }
  if (tabName === "runtime" || tabName === "engines" || tabName === "auth") {
    renderSettingsConfigPanels();
  } else if (tabName === "env") {
    renderEnvEditor();
  }
  if (activeGlobalView === "settings") {
    syncPermalink("push");
  }
}

function renderSettingsView() {
  switchSettingsTab(activeSettingsTab);
}

function setEngineTab(engineId, autoSelectItem = false) {
  activeEngineTab = engineId;
  for (const btn of document.querySelectorAll(".engine-switch-btn")) {
    const isAct = btn.dataset.engineTab === engineId;
    btn.classList.toggle("active", isAct);
    btn.setAttribute("aria-selected", String(isAct));
  }
  if (elSubnavVeCore) elSubnavVeCore.classList.toggle("hidden", engineId !== "ve-core");
  if (elSubnavHttpApi) elSubnavHttpApi.classList.toggle("hidden", engineId !== "http-api");
  if (elSubnavBrowser) elSubnavBrowser.classList.toggle("hidden", engineId !== "browser");
  if (elExplorerQuickRow) elExplorerQuickRow.classList.toggle("hidden", engineId !== "ve-core");
  if (elExplorerSearch) {
    elExplorerSearch.placeholder =
      engineId === "http-api"
        ? "API-Route suchen (z. B. /api/levels)…"
        : engineId === "browser"
          ? "Browser-Route suchen (z. B. /admin, /dashboard)…"
          : "Stories, Pages, Komponenten suchen…";
  }

  if (autoSelectItem) {
    if (engineId === "http-api") {
      activeBrowserTarget = null;
      const apis = engineState?.spec?.api_routes || [];
      const target =
        activeApiRoute ||
        lastVisitedApiRoute ||
        apis.find((a) => (engineState?.spec?.http_contracts || []).some((h) => h.path === a.route)) ||
        apis[0];
      if (target) {
        openApiView(target);
        return;
      }
    } else if (engineId === "browser") {
      activeApiRoute = null;
      const pages = (engineState?.spec?.pages || []).filter((p) => !p.route.includes("[..."));
      const target =
        activeBrowserTarget ||
        lastVisitedBrowserTarget ||
        pages.find((p) => p.route === "/[lang]" || p.route === "/") ||
        pages[0];
      if (target) {
        openBrowserView(target);
        return;
      }
    } else {
      activeBrowserTarget = null;
      if (activeApiRoute) {
        closeApiView();
      } else {
        syncLayoutChrome();
        renderRoutes();
        renderBranchController();
      }
      if (activeGlobalView !== "workbench") {
        switchGlobalView("workbench");
      }
    }
  }
  renderExplorer();
}

function showStageBanner(html, isError = false) {
  elStageBanner.classList.remove("hidden", "error");
  if (isError) elStageBanner.classList.add("error");
  elStageBanner.innerHTML = `<div class="stage-banner-body">${html}</div>
    <button type="button" class="btn btn-small btn-ghost" id="btn-close-banner">✕</button>`;
  const closeBtn = document.getElementById("btn-close-banner");
  if (closeBtn) closeBtn.addEventListener("click", hideStageBanner);
}

function hideStageBanner() {
  elStageBanner.classList.add("hidden");
  elStageBanner.innerHTML = "";
}

function switchInspectorTab(tabName) {
  activeInspectorTab = tabName;
  for (const btn of document.querySelectorAll(".insp-tab")) {
    const isAct = btn.dataset.tab === tabName;
    btn.classList.toggle("active", isAct);
    btn.setAttribute("aria-selected", String(isAct));
  }
  for (const panel of document.querySelectorAll(".insp-panel")) {
    panel.classList.toggle("active", panel.id === `panel-${tabName}`);
  }
}

function getActiveComponentEntry() {
  const mounted = engineState?.manifest?.components || [];
  if (mounted.length === 0) return null;
  const activeRoute = sandboxSnapshot?.route || engineState.manifest.default_route;
  return mounted.find((c) => c.route === activeRoute) || mounted[0];
}

function getActiveComponentSpec() {
  const entry = getActiveComponentEntry();
  if (!entry || !engineState?.spec?.ui_components) return null;
  return (
    engineState.spec.ui_components.find(
      (c) => c.name === entry.name && c.module_path === entry.file_path
    ) ||
    engineState.spec.ui_components.find((c) => c.name === entry.name) ||
    null
  );
}

function deriveDomain(pathOrRoute) {
  const p = String(pathOrRoute || "").replace(/\\/g, "/").toLowerCase();
  const checks = [
    ["Auth", ["/login", "/register", "/auth", "(auth)", "password", "sign-in", "signup"]],
    ["Dashboard", ["/dashboard", "dashboard"]],
    ["Decks", ["/decks", "deck"]],
    ["Goals", ["/goals", "goal"]],
    ["Practice & SRS", ["/practice", "/training", "/review", "srs", "flashcard", "quiz"]],
    ["Dictionary", ["/dictionary", "vocable", "dictionary", "hanzi", "pinyin"]],
    ["Resources & Grammar", ["/grammar", "/resources", "/blog", "/courses", "grammar"]],
    ["Pricing & Billing", ["/pricing", "/subscription", "pricing", "plan-selector", "stripe"]],
    ["Profile & Account", ["/profile", "/settings", "account"]],
    ["Admin", ["/admin", "admin"]],
    ["Newsletter & Feedback", ["newsletter", "feedback", "report-content"]],
  ];
  for (const [label, patterns] of checks) {
    if (patterns.some((kw) => p.includes(kw))) return label;
  }
  if (p.startsWith("components/ui/")) return "UI Primitives";
  if (p.startsWith("components/")) return "Shared Components";
  if (p.startsWith("app/api/")) return "API Routes";
  return "App / Sonstige";
}

function isInteractiveComponent(c) {
  return (
    (c.actions && c.actions.length > 0) ||
    (c.extracted_ui?.inputs && c.extracted_ui.inputs.length > 0) ||
    (c.extracted_ui?.fetch_calls && c.extracted_ui.fetch_calls.length > 0) ||
    (c.extracted_ui?.member_calls &&
      c.extracted_ui.member_calls.some((m) =>
        /client|api|service|action|auth/i.test(m)
      )) ||
    Boolean(c.extracted_ui?.has_form)
  );
}

function syncEnvDraftFromEngine() {
  if (!engineState) return;
  const active = engineState.active_env || engineState.manifest?.env_vars || {};
  envDraft = { ...active };
  envDirty = false;
  updateEnvIndicators();
}

function countEnvOverrides() {
  if (!engineState) return 0;
  const defaults = {};
  for (const ev of engineState.spec?.env_vars || []) {
    if (!ev.is_secret && ev.default_value !== null && ev.default_value !== undefined) {
      defaults[ev.name] = ev.default_value;
    }
  }
  defaults.NODE_ENV = defaults.NODE_ENV || "development";
  const active = engineState.active_env || engineState.manifest?.env_vars || {};
  let count = 0;
  for (const [k, v] of Object.entries(active)) {
    if (defaults[k] !== v) count += 1;
  }
  return count;
}

function updateEnvIndicators() {
  const ov = countEnvOverrides();
  const totalVars = (engineState?.spec?.env_vars || []).length + customEnvKeys.length;
  if (elSettingsEnvCount) elSettingsEnvCount.textContent = String(totalVars);
  if (elEnvDirtyHint) {
    elEnvDirtyHint.textContent = envDirty ? "Ungespeicherte Änderungen" : ov > 0 ? `${ov} aktiv überschrieben` : "Standardwerte aktiv";
  }
  if (btnEnvApply) btnEnvApply.disabled = !envDirty;
  updatePluginBadges();
}

function isRouteSpecialFile(filePath) {
  const p = String(filePath || "").replace(/\\/g, "/");
  return /(?:^|\/)(?:page|layout|loading|error|global-error|not-found|template|default)\.tsx?$/.test(p);
}

function getAllMountableComponents() {
  return (engineState?.spec?.ui_components || []).filter(
    (c) => c.is_exported && !isRouteSpecialFile(c.module_path)
  );
}

function renderHeaderAndDiagnostics() {
  if (!engineState) return;
  const allComps = getAllMountableComponents();
  const pages = engineState.spec.pages || [];
  const apis = engineState.spec.api_routes || [];
  const stories = engineState.spec.stories || [];
  const logicCases = engineState.spec.logic_cases || [];
  const verified = allComps.filter((c) => c.actions && c.actions.length > 0);
  const interactive = allComps.filter((c) => isInteractiveComponent(c));

  elProjectName.textContent = engineState.spec.project_name;

  if (elCountStories) elCountStories.textContent = String(stories.length);
  if (elCountComponents) elCountComponents.textContent = String(allComps.length);
  if (elCountPages) elCountPages.textContent = String(pages.length);
  if (elCountApis) elCountApis.textContent = String(apis.length);
  if (elCountBrowserPages) elCountBrowserPages.textContent = String(pages.filter((p) => !p.route.includes("[...")).length);
  if (elCountBrowserStories) elCountBrowserStories.textContent = String(getLiveBrowserStories().length);
  if (elCountCompAll) elCountCompAll.textContent = String(allComps.length);
  if (elCountCompVerified) elCountCompVerified.textContent = String(verified.length);
  if (elCountCompInteractive) elCountCompInteractive.textContent = String(interactive.length);

  // VE Core explorer only contains Pages and Components (User Stories live exclusively in Chromium)
  if (activeExplorerFilter !== "pages" && activeExplorerFilter !== "components") {
    setExplorerFilter("pages");
  }

  setPill(
    elBadgeSpec,
    engineState.model_report.spec_valid ? "SPEC · VERIFIED" : "SPEC · DEFECT",
    engineState.model_report.spec_valid ? "pass" : "fail"
  );
  setPill(
    elBadgeStatic,
    engineState.model_report.ui_static_valid ? "STATIC UI · PASS" : "STATIC UI · DEFECT",
    engineState.model_report.ui_static_valid ? "pass" : "fail"
  );

  const snapDiff = engineState.snapshot_diff;
  if (!snapDiff) {
    setPill(elBadgeSnap, "SNAP · UNLOCKED", "warn");
    if (elSettingsSnapDot) elSettingsSnapDot.textContent = "Offen";
  } else if (snapDiff.identical) {
    setPill(elBadgeSnap, "SNAP · LOCKED", "pass");
    if (elSettingsSnapDot) elSettingsSnapDot.textContent = "✓";
  } else {
    setPill(elBadgeSnap, `SNAP · DRIFT (${snapDiff.changes.length})`, "fail");
    if (elSettingsSnapDot) elSettingsSnapDot.textContent = `!${snapDiff.changes.length}`;
  }

  const reports = [
    engineState.logic_report,
    engineState.api_report,
    engineState.story_report,
    engineState.driver_report,
    engineState.browser_report,
  ].filter(Boolean);
  if (reports.length > 0) {
    const passed = reports.reduce((acc, r) => acc + (r.passed_branches || 0), 0);
    const total = reports.reduce((acc, r) => acc + (r.total_branches || 0), 0);
    const allOk = reports.every((r) => r.passed);
    setPill(elBadgeVerify, `${passed}/${total}`, allOk ? "pass" : "fail");
    elTabCountOracles.textContent = `${passed}/${total}`;
  } else {
    const apiReadyCount =
      (engineState.spec.http_contracts || []).reduce((acc, h) => acc + (h.cases?.length || 0), 0) +
      (engineState.spec.api_routes || []).length;
    const browserCfg = getBrowserEngineConfig();
    const concretePageCount = pages.filter((p) => !p.route.includes("[...")).length;
    const browserPagesEst = browserCfg?.scope === "smoke" ? Math.min(10, concretePageCount) : concretePageCount;
    const browserStoriesEst = browserCfg?.include_stories !== false ? getLiveBrowserStories().length : 0;
    const browserEst = browserCfg?.enabled !== false ? browserPagesEst + browserStoriesEst : 0;
    const readyTotal =
      (engineState.manifest.scenarios || []).length +
      (engineState.spec.logic_cases || []).length +
      apiReadyCount +
      browserEst;
    setPill(elBadgeVerify, `${readyTotal} bereit`, "neutral");
    elTabCountOracles.textContent = String(readyTotal);
  }

  // Diagnostics (sync both right Inspector Oracles tab and Settings → Snapshot & Diagnose)
  const diags = engineState.model_report.diagnostics || [];
  const diagHtml =
    diags.length === 0
      ? `<div class="diag-ok">✓ Keine Spec-, Static-UI- oder Contract-Drift-Fehler im Projekt erkannt.</div>`
      : diags
          .map(
            (d) =>
              `<div class="diag-item ${d.severity === "error" ? "error" : ""}"><strong>[${escapeHtml(d.blame)}] ${escapeHtml(d.code)}</strong> — ${escapeHtml(d.message)}</div>`
          )
          .join("");
  if (elDiagnosticsBox) elDiagnosticsBox.innerHTML = diagHtml;
  if (elSettingsDiagnosticsBox) elSettingsDiagnosticsBox.innerHTML = diagHtml;
}

function setExplorerFilter(tabName, compSubFilter = null) {
  activeExplorerFilter = tabName;
  if (compSubFilter !== null) {
    activeComponentSubFilter = compSubFilter;
  }
  for (const t of document.querySelectorAll("#subnav-ve-core .subnav-tab")) {
    const isAct = t.dataset.filter === tabName;
    t.classList.toggle("active", isAct);
    t.setAttribute("aria-selected", String(isAct));
  }
  for (const chip of document.querySelectorAll("[data-comp-filter]")) {
    chip.classList.toggle("active", chip.dataset.compFilter === activeComponentSubFilter);
  }
}

function renderExplorer() {
  if (!engineState) return;
  const query = (elExplorerSearch.value || "").trim().toLowerCase();
  const activeEntry = getActiveComponentEntry();

  if (elCompSubfilters) {
    elCompSubfilters.classList.toggle(
      "hidden",
      activeEngineTab !== "ve-core" || activeExplorerFilter !== "components"
    );
  }

  const allExportedComps = getAllMountableComponents();
  const listMode =
    activeEngineTab === "http-api"
      ? "apis"
      : activeEngineTab === "browser"
        ? "browser"
        : activeExplorerFilter;

  let items = [];
  if (activeEngineTab === "http-api") {
    items = (engineState.spec.api_routes || []).map((a) => ({
      kind: "api",
      name: a.route,
      path: a.file_path,
      domain: deriveDomain(a.route),
      methods: a.methods || [],
      statuses: a.observed_statuses || [],
      errorCodes: a.observed_error_codes || [],
      requiresAuth: Boolean(a.requires_auth),
      hasHttpContract: (engineState.spec.http_contracts || []).some((h) => h.path === a.route),
      raw: a,
    }));
  } else if (activeEngineTab === "browser") {
    if (activeBrowserSubTab === "stories") {
      items = getLiveBrowserStories().map((st) => {
        const explicitRole = st.role ? String(st.role).toLowerCase() : null;
        const isAuthed = explicitRole
          ? explicitRole !== "guest" && explicitRole !== "anon"
          : String(st.target_file || "").includes("(authed)") ||
            String(st.target_file || "").includes("(studio)") ||
            st.target.includes("/admin") ||
            st.target.includes("/dashboard") ||
            st.target.includes("/decks") ||
            st.target.includes("/goals") ||
            st.target.includes("/profile") ||
            st.target.includes("/practice");
        return {
          kind: "browser_story",
          id: st.id,
          name: st.title,
          path: `story::${st.id}`,
          domain: st.feature || "E2E Stories",
          stepCount: (st.steps || []).length,
          role: explicitRole,
          isAuthed,
          raw: st,
        };
      });
    } else {
      items = (engineState.spec.pages || [])
        .filter((p) => !p.route.includes("[..."))
        .map((p) => ({
          kind: "browser_page",
          name: p.route,
          path: p.file_path,
          domain: deriveDomain(p.route + " " + p.file_path),
          isAuthed:
            String(p.file_path || "").includes("(authed)") ||
            String(p.file_path || "").includes("(studio)") ||
            p.route.includes("/admin") ||
            p.route.includes("/dashboard") ||
            p.route.includes("/decks") ||
            p.route.includes("/goals") ||
            p.route.includes("/profile") ||
            p.route.includes("/practice"),
          raw: p,
        }));
    }
  } else if (activeExplorerFilter === "stories") {
    items = (engineState.spec.stories || []).map((st) => ({
      kind: "story",
      id: st.id,
      name: st.title,
      path: `${st.target_kind === "page" ? "Page " : "<"}${st.target}${st.target_kind === "page" ? "" : " />"} · ${st.steps.length} Schritte`,
      domain: st.feature || "User Stories",
      stepCount: st.steps.length,
      envCount: Object.keys(st.env_overrides || {}).length,
      raw: st,
    }));
  } else if (activeExplorerFilter === "components") {
    items = allExportedComps
      .filter((c) => {
        if (activeComponentSubFilter === "verified") return Boolean(c.actions && c.actions.length > 0);
        if (activeComponentSubFilter === "interactive") return isInteractiveComponent(c);
        return true;
      })
      .map((c) => ({
        kind: "component",
        name: c.name,
        path: c.module_path,
        domain: deriveDomain(c.module_path),
        verified: Boolean(c.actions && c.actions.length > 0),
        isClient: c.is_client,
        branchCount: (c.actions || []).reduce((acc, a) => acc + (a.branches?.length || 0), 0),
        raw: c,
      }));
  } else if (activeExplorerFilter === "pages") {
    items = (engineState.spec.pages || []).map((p) => ({
      kind: "page",
      name: p.route,
      path: p.file_path,
      domain: deriveDomain(p.route + " " + p.file_path),
      isAsyncRsc: p.is_async_rsc,
      importedComponents: p.imported_components || [],
      raw: p,
    }));
  }

  if (query) {
    items = items.filter(
      (it) =>
        it.name.toLowerCase().includes(query) ||
        it.path.toLowerCase().includes(query) ||
        it.domain.toLowerCase().includes(query)
    );
  }

  // Index suite verification results so EVERY left Explorer item immediately shows its last run badge!
  const suiteBrowserStoryById = new Map();
  const suiteBrowserPageByFile = new Map();
  for (const r of engineState.browser_report?.results || []) {
    if (String(r.scenario_id || "").startsWith("browser_story::")) {
      suiteBrowserStoryById.set(String(r.scenario_id).slice("browser_story::".length), r);
    } else if (r.observed?.route) {
      suiteBrowserPageByFile.set(r.observed.route, r);
    }
  }
  const suiteApiByFile = new Map();
  for (const r of engineState.api_report?.results || []) {
    const k = r.observed?.route || "";
    if (!k) continue;
    if (!suiteApiByFile.has(k)) suiteApiByFile.set(k, []);
    suiteApiByFile.get(k).push(r);
  }
  const suiteUiByComp = new Map();
  for (const r of engineState.driver_report?.results || []) {
    if (!suiteUiByComp.has(r.component)) suiteUiByComp.set(r.component, []);
    suiteUiByComp.get(r.component).push(r);
  }

  const prevScrollTop = elExplorerList.scrollTop;
  elExplorerList.innerHTML = "";
  if (items.length === 0) {
    elExplorerList.innerHTML = `<div class="empty-hint">Keine Einträge für „${escapeHtml(query || listMode)}“ gefunden.</div>`;
    return;
  }

  // Group by domain
  const groups = new Map();
  for (const it of items) {
    if (!groups.has(it.domain)) groups.set(it.domain, []);
    groups.get(it.domain).push(it);
  }

  const sortedDomains = [...groups.keys()].sort((a, b) => a.localeCompare(b));
  for (const dom of sortedDomains) {
    const groupItems = groups.get(dom).sort((a, b) => a.name.localeCompare(b.name));
    const groupKey = `${listMode}:${dom}`;
    const details = document.createElement("details");
    details.className = "domain-group";
    // Consistent across ALL tabs (Stories, Pages, Komponenten, APIs): expanded by default, collapse optional & remembered!
    details.open = query.length > 0 || !collapsedGroups.has(groupKey);
    details.addEventListener("toggle", () => {
      if (query.length > 0) return;
      if (details.open) collapsedGroups.delete(groupKey);
      else collapsedGroups.add(groupKey);
    });

    const summary = document.createElement("summary");
    summary.innerHTML = `<span>${escapeHtml(dom)}</span><span class="tab-count">${groupItems.length}</span>`;
    details.appendChild(summary);

    const container = document.createElement("div");
    container.className = "domain-items";

    for (const it of groupItems) {
      const btn = document.createElement("a");
      btn.href = buildPermalinkForItem(it);
      const isActive = pendingNav
        ? (it.kind === "story" && pendingNav.kind === "story" && pendingNav.id === it.id) ||
          (it.kind === "component" &&
            pendingNav.kind === "component" &&
            pendingNav.name === it.name &&
            (!pendingNav.filePath || pendingNav.filePath === it.path)) ||
          (it.kind === "page" && pendingNav.kind === "page" && pendingNav.filePath === it.path)
        : (it.kind === "api" && activeApiRoute && activeApiRoute.file_path === it.path) ||
          ((it.kind === "browser_page" || it.kind === "browser_story") && activeBrowserTarget && activeBrowserTarget.file_path === it.path) ||
          (!activeApiRoute && !activeBrowserTarget && it.kind === "story" && activeStory && activeStory.id === it.id) ||
          (!activeApiRoute &&
            !activeBrowserTarget &&
            it.kind === "component" &&
            activeEntry &&
            activeEntry.name === it.name &&
            activeEntry.file_path === it.path) ||
          (!activeApiRoute &&
            !activeBrowserTarget &&
            it.kind === "page" &&
            engineState?.manifest?.selected_page &&
            engineState.manifest.selected_page.file_path === it.path);
      const isLoadingItem = Boolean(pendingNav && isActive);
      btn.className = `entry-item ${isActive ? "active" : ""} ${isLoadingItem ? "loading" : ""}`;

      if (it.kind === "story") {
        const envTag = it.envCount > 0 ? `<span class="micro-tag rsc">.env</span>` : "";
        btn.innerHTML = `
          <div class="entry-item-top">
            <span class="entry-name">▶ ${escapeHtml(it.name)}</span>
            <span class="entry-badges">${envTag}<span class="micro-tag verified">${it.stepCount} Steps</span></span>
          </div>
          <span class="entry-path">${escapeHtml(it.path)}</span>
        `;
        btn.addEventListener("click", (e) => {
          if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
          e.preventDefault();
          selectStoryEntry(it.raw, false);
        });
      } else if (it.kind === "component") {
        const uiResList = suiteUiByComp.get(it.name) || [];
        const uiStatusPill = uiResList.length
          ? uiResList.every((r) => r.passed)
            ? `<span class="micro-tag verified" title="Verifiziert">✓</span>`
            : `<span class="micro-tag http-del" title="Fehler">✗</span>`
          : "";
        const badgeHtml = it.verified
          ? `<span class="micro-tag verified">★ ${it.branchCount}</span>`
          : !it.isClient
            ? `<span class="micro-tag rsc">RSC</span>`
            : it.raw.extracted_ui?.fetch_calls?.length
              ? `<span class="micro-tag">fetch</span>`
              : it.raw.extracted_ui?.inputs?.length
                ? `<span class="micro-tag">form</span>`
                : `<span class="micro-tag">ui</span>`;
        btn.innerHTML = `
          <div class="entry-item-top">
            <span class="entry-name">&lt;${escapeHtml(it.name)} /&gt;</span>
            <span class="entry-badges">${uiStatusPill}${badgeHtml}</span>
          </div>
          <span class="entry-path" title="${escapeHtml(it.path)}">${escapeHtml(it.path)}</span>
        `;
        btn.addEventListener("click", (e) => {
          if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
          e.preventDefault();
          selectComponentEntry(it.name, it.path);
        });
      } else if (it.kind === "page") {
        const mountedChild = findMountableChildForPage(it.raw);
        const typeTag = it.isAsyncRsc
          ? `<span class="micro-tag rsc">RSC</span>`
          : `<span class="micro-tag">Client</span>`;
        const suitePg = suiteBrowserPageByFile.get(it.path);
        const pgWarn = Boolean(suitePg?.passed && String(suitePg?.outcome || "").includes("⚠"));
        const pgPill = suitePg
          ? !suitePg.passed
            ? `<span class="micro-tag http-del" title="Chromium Fehler">✗</span>`
            : pgWarn
              ? `<span class="micro-tag http-post" title="Chromium Warnung">⚠</span>`
              : `<span class="micro-tag verified" title="Chromium bestanden">✓</span>`
          : "";
        btn.innerHTML = `
          <div class="entry-item-top">
            <span class="entry-name">${escapeHtml(it.name)}</span>
            <span class="entry-badges">${pgPill}${typeTag}</span>
          </div>
          <span class="entry-path" title="${escapeHtml(it.path)}">${mountedChild ? `→ <${escapeHtml(mountedChild.name)} />` : escapeHtml(it.path)}</span>
        `;
        btn.addEventListener("click", (e) => {
          if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
          e.preventDefault();
          handlePageClick(it.raw);
        });
      } else if (it.kind === "browser_story") {
        const lastRes = browserRunResults[it.path];
        const suiteRes = suiteBrowserStoryById.get(it.id);
        let statusBadge = `<span class="micro-tag">${it.stepCount} Steps</span>`;
        if (lastRes) {
          statusBadge = !lastRes.passed
            ? `<span class="micro-tag http-del">✗ FAIL</span>`
            : lastRes.warning
              ? `<span class="micro-tag http-post">⚠ WARN</span>`
              : `<span class="micro-tag verified">✓ PASS</span>`;
        } else if (suiteRes) {
          const isWarn = Boolean(suiteRes.passed && String(suiteRes.outcome || "").includes("⚠"));
          statusBadge = !suiteRes.passed
            ? `<span class="micro-tag http-del">✗ FAIL</span>`
            : isWarn
              ? `<span class="micro-tag http-post">⚠ WARN</span>`
              : `<span class="micro-tag verified">✓ PASS</span>`;
        }
        const authIcon = it.isAuthed ? `<span class="micro-tag" title="Auth-geschützt">🔒</span>` : "";
        btn.innerHTML = `
          <div class="entry-item-top">
            <span class="entry-name">▶ ${escapeHtml(it.name)}</span>
            <span class="entry-badges">${authIcon}${statusBadge}</span>
          </div>
          <span class="entry-path" title="${escapeHtml(it.raw.target)}">${escapeHtml(materializeBrowserRouteForUi(it.raw.target))}</span>
        `;
        btn.addEventListener("click", (e) => {
          if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
          e.preventDefault();
          openBrowserStoryView(it.raw);
        });
      } else if (it.kind === "browser_page") {
        const lastRes = browserRunResults[it.path];
        const suiteRes = suiteBrowserPageByFile.get(it.path);
        let statusBadge = "";
        if (lastRes) {
          statusBadge = !lastRes.passed
            ? `<span class="micro-tag http-del">✗ FAIL</span>`
            : lastRes.warning
              ? `<span class="micro-tag http-post">⚠ ${lastRes.status || "WARN"}</span>`
              : `<span class="micro-tag verified">✓ ${lastRes.status || 200}</span>`;
        } else if (suiteRes) {
          const td = (suiteRes.trace || []).find((t) => t.kind === "browser_run")?.data || {};
          const stCode = td.status || 200;
          const isWarn = Boolean(suiteRes.passed && (td.warning || String(suiteRes.outcome || "").includes("⚠")));
          statusBadge = !suiteRes.passed
            ? `<span class="micro-tag http-del">✗ FAIL</span>`
            : isWarn
              ? `<span class="micro-tag http-post">⚠ ${stCode}</span>`
              : `<span class="micro-tag verified">✓ ${stCode}</span>`;
        }
        const authIcon = it.isAuthed ? `<span class="micro-tag" title="Auth-geschützt">🔒</span>` : "";
        btn.innerHTML = `
          <div class="entry-item-top">
            <span class="entry-name">${escapeHtml(it.name)}</span>
            <span class="entry-badges">${authIcon}${statusBadge}</span>
          </div>
          <span class="entry-path" title="${escapeHtml(it.path)}">${escapeHtml(materializeBrowserRouteForUi(it.name))}</span>
        `;
        btn.addEventListener("click", (e) => {
          if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
          e.preventDefault();
          openBrowserView(it.raw);
        });
      } else if (it.kind === "api") {
        const apiSuiteList = suiteApiByFile.get(it.path) || [];
        const apiStatusTag = apiSuiteList.length
          ? apiSuiteList.every((r) => r.passed)
            ? `<span class="micro-tag verified" title="API-Suite bestanden">✓</span>`
            : `<span class="micro-tag http-del" title="API-Fehler">✗</span>`
          : "";
        const methodTags = it.methods
          .map((m) => {
            const cls = m === "GET" ? "http-get" : m === "DELETE" ? "http-del" : "http-post";
            return `<span class="micro-tag ${cls}">${escapeHtml(m)}</span>`;
          })
          .join("");
        const authIcon = it.requiresAuth ? `<span class="micro-tag" title="Auth-geschützt">🔒</span>` : "";
        btn.innerHTML = `
          <div class="entry-item-top">
            <span class="entry-name">${escapeHtml(it.name)}</span>
            <span class="entry-badges">${apiStatusTag}${authIcon}${methodTags}</span>
          </div>
          <span class="entry-path">Status: ${escapeHtml(it.statuses.join(", ") || "200")}${it.errorCodes.length ? ` · Codes: ${escapeHtml(it.errorCodes.slice(0, 3).join(", "))}` : ""}</span>
        `;
        btn.addEventListener("click", (e) => {
          if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
          e.preventDefault();
          handleApiClick(it.raw);
        });
      }

      container.appendChild(btn);
    }

    details.appendChild(container);
    elExplorerList.appendChild(details);
  }
  elExplorerList.scrollTop = prevScrollTop;
}

function findMountableChildForPage(page) {
  const clients = (engineState?.spec?.ui_components || []).filter((c) => c.is_client && c.is_exported);
  for (const imp of page.imported_components || []) {
    const found = clients.find((c) => c.name === imp);
    if (found) return found;
  }
  const pageDir = page.file_path.replace(/\/page\.tsx?$/, "");
  return (
    clients.find((c) => c.module_path.startsWith(pageDir + "/_components/")) ||
    clients.find((c) => c.module_path.startsWith(pageDir + "/")) ||
    null
  );
}

function showStageLoader(title, subtitle = "Deterministisches Bundle wird vorbereitet…") {
  if (!elStageLoader) return;
  if (elStageLoaderTitle) elStageLoaderTitle.textContent = title;
  if (elStageLoaderSub) elStageLoaderSub.textContent = subtitle;
  elStageLoader.classList.remove("hidden");
}

function hideStageLoader() {
  if (elStageLoader) elStageLoader.classList.add("hidden");
  elSyncDot.textContent = "BEREIT";
  elSyncDot.classList.remove("paused");
}

function beginOptimisticNavigation(meta, loaderTitle, loaderSub) {
  activeApiRoute = null;
  activeBrowserTarget = null;
  activeGlobalView = "workbench";
  statusViewOpen = false;
  settingsViewOpen = false;
  if (activeEngineTab !== "ve-core") {
    setEngineTab("ve-core", false);
  }
  syncLayoutChrome();
  if (activeNavAbort) {
    try { activeNavAbort.abort(); } catch {}
  }
  activeNavAbort = new AbortController();
  const seq = ++navSeq;
  pendingNav = meta;

  if (meta.badge) elActiveEntryBadge.textContent = meta.badge;
  if (meta.route) elCurrentRoute.textContent = meta.route;
  elSyncDot.textContent = "LÄDT…";
  elSyncDot.classList.add("paused");
  elGate.classList.add("hidden");
  hideStageBanner();
  showStageLoader(loaderTitle, loaderSub);
  renderExplorer();
  syncPermalink("push");
  return { seq, signal: activeNavAbort.signal };
}

async function handlePageClick(page) {
  activeStory = null;
  storyStepStates = {};
  renderStoryRunnerCard();
  const { seq, signal } = beginOptimisticNavigation(
    {
      kind: "page",
      filePath: page.file_path,
      route: page.route,
      badge: `PAGE · ${page.component_name || page.route}`,
    },
    `Lade Page ${page.route}…`,
    page.file_path
  );
  try {
    const res = await fetch("/api/select-page", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ file_path: page.file_path, route: page.route }),
      signal,
    });
    if (seq !== navSeq) return;
    const data = await res.json();
    if (seq !== navSeq) return;
    if (!res.ok || data.error) {
      pendingNav = null;
      hideStageLoader();
      // Fallback: mount primary child client component if page cannot bundle standalone
      const fallback = findMountableChildForPage(page);
      if (fallback) {
        await selectComponentEntry(fallback.name, fallback.module_path);
        showStageBanner(
          `<span><strong>Page ${escapeHtml(page.route)}</strong>: Server-Page-Fallback auf &lt;${escapeHtml(fallback.name)} /&gt; (${escapeHtml(data.error || "Build-Hinweis")})</span>`
        );
      } else {
        renderExplorer();
        showStageBanner(
          `<span><strong>Page-Mount fehlgeschlagen (${escapeHtml(page.route)}):</strong> ${escapeHtml(data.error || `HTTP ${res.status}`)}</span>`,
          true
        );
      }
      return;
    }
    pendingNav = null;
    engineState = data;
    sandboxSnapshot = null;
    showStageLoader(`Rendere Page ${page.route}…`, "Sandbox wird initialisiert…");
    iframe.src = `/sandbox/frame.html?t=${Date.now()}`;
    renderAll();

    // Show quick jump buttons to child client components of this page (if any)
    const clients = (engineState?.spec?.ui_components || []).filter((c) => c.is_client && c.is_exported);
    const pageDir = page.file_path.replace(/\/page\.tsx?$/, "");
    const related = clients.filter(
      (c) => (page.imported_components || []).includes(c.name) || c.module_path.startsWith(pageDir + "/")
    );
    if (related.length > 0) {
      const buttons = related
        .slice(0, 5)
        .map(
          (c) =>
            `<button type="button" class="btn btn-small" data-jump-comp="${escapeHtml(c.name)}" data-jump-file="${escapeHtml(c.module_path)}">&lt;${escapeHtml(c.name)} /&gt;</button>`
        )
        .join("");
      showStageBanner(
        `<span><strong>Full Page: ${escapeHtml(page.route)}</strong> (${page.is_async_rsc ? "RSC" : "Client"}) · Isolierte Komponenten:</span> ${buttons}`
      );
      for (const b of elStageBanner.querySelectorAll("[data-jump-comp]")) {
        b.addEventListener("click", () =>
          selectComponentEntry(b.dataset.jumpComp, b.dataset.jumpFile)
        );
      }
    }
  } catch (err) {
    if (err?.name === "AbortError" || seq !== navSeq) return;
    pendingNav = null;
    hideStageLoader();
    renderExplorer();
    showStageBanner(`<span><strong>Netzwerkfehler:</strong> ${escapeHtml(err.message || String(err))}</span>`, true);
  }
}

function openApiView(api) {
  activeApiRoute = api;
  lastVisitedApiRoute = api;
  activeBrowserTarget = null;
  activeStory = null;
  storyStepStates = {};
  pendingNav = null;
  activeGlobalView = "workbench";
  statusViewOpen = false;
  settingsViewOpen = false;
  if (activeEngineTab !== "http-api") {
    setEngineTab("http-api", false);
  }
  hideStageLoader();
  hideStageBanner();
  elGate.classList.add("hidden");
  renderStoryRunnerCard();
  syncLayoutChrome();
  renderRoutes();
  renderExplorer();
  renderApiView();
  syncPermalink("push");
}

function closeApiView() {
  if (!activeApiRoute) return;
  activeApiRoute = null;
  syncLayoutChrome();
  renderRoutes();
  renderBranchController();
  renderPropsEditor();
}

function handleApiClick(api) {
  openApiView(api);
}

function buildApiUrlFromParams(routeTemplate, pathValues, queryValues) {
  let concrete = String(routeTemplate || "/api")
    .split("/")
    .map((seg) => {
      let key = null;
      if (seg.startsWith("[[...") && seg.endsWith("]]")) key = seg.slice(5, -2);
      else if (seg.startsWith("[...") && seg.endsWith("]")) key = seg.slice(4, -1);
      else if (seg.startsWith("[") && seg.endsWith("]")) key = seg.slice(1, -1);
      if (!key) return seg;
      const val = pathValues?.[key];
      return val !== undefined && String(val).trim() !== "" ? encodeURIComponent(String(val).trim()) : "sample";
    })
    .join("/");
  const qs = new URLSearchParams();
  for (const [k, v] of Object.entries(queryValues || {})) {
    if (v !== undefined && v !== null && String(v).trim() !== "") {
      qs.set(k, String(v).trim());
    }
  }
  const qStr = qs.toString();
  return qStr ? `${concrete}?${qStr}` : concrete;
}

function buildBodyJsonFromSchemaFields(bodyFields, bodyValues) {
  const obj = {};
  for (const f of bodyFields || []) {
    const raw = bodyValues?.[f.name];
    if (raw === undefined || raw === null || String(raw) === "") continue;
    if (f.ty === "number") {
      const n = Number(raw);
      obj[f.name] = Number.isFinite(n) ? n : raw;
    } else if (f.ty === "boolean") {
      obj[f.name] = String(raw) === "true" || raw === true;
    } else if (f.ty === "array" || f.ty === "object") {
      try { obj[f.name] = JSON.parse(String(raw)); } catch { obj[f.name] = raw; }
    } else {
      obj[f.name] = String(raw);
    }
  }
  return JSON.stringify(obj, null, 2);
}

function ensureMethodDraftParams(draft, api, methodSchema) {
  if (!draft.pathValues) draft.pathValues = {};
  if (!draft.queryValuesByMethod) draft.queryValuesByMethod = {};
  if (!draft.bodyValuesByMethod) draft.bodyValuesByMethod = {};
  const m = draft.method || "GET";
  if (!draft.queryValuesByMethod[m]) {
    const qv = {};
    for (const qp of methodSchema?.query_params || []) {
      qv[qp.name] = qp.example ?? (qp.ty === "number" ? "1" : qp.ty === "boolean" ? "true" : "");
    }
    draft.queryValuesByMethod[m] = qv;
  }
  for (const pp of methodSchema?.path_params || []) {
    if (draft.pathValues[pp.name] === undefined) {
      draft.pathValues[pp.name] = pp.example ?? "sample";
    }
  }
  if (!draft.bodyValuesByMethod[m]) {
    const bv = {};
    for (const bf of methodSchema?.body_fields || []) {
      bv[bf.name] = bf.example ?? (bf.ty === "number" ? "1" : bf.ty === "boolean" ? "true" : "");
    }
    draft.bodyValuesByMethod[m] = bv;
  }
  if (!draft.urlTouchedByMethod?.[m]) {
    draft.url = buildApiUrlFromParams(api.route, draft.pathValues, draft.queryValuesByMethod[m]);
  }
  if (!draft.bodyTouchedByMethod?.[m] && (methodSchema?.body_fields || []).length > 0 && m !== "GET" && m !== "HEAD") {
    draft.body = buildBodyJsonFromSchemaFields(methodSchema.body_fields, draft.bodyValuesByMethod[m]);
  }
}

function renderHttpExchangeHtml(result, defaultOpen = false) {
  if (!result) return "";
  const ev = (result.trace || []).find((t) => t.kind === "http_response" && t.data);
  const ex = ev?.data;
  const fallbackBody = result.observed?.body_text;
  if (!ex && !fallbackBody) return "";

  const status = ex?.status;
  const statusCls =
    status >= 200 && status < 300
      ? "pill-pass"
      : status >= 500
        ? "pill-fail"
        : "pill-warn";
  const formattedBody =
    ex?.body_json !== null && ex?.body_json !== undefined
      ? JSON.stringify(ex.body_json, null, 2)
      : (ex?.body_text ?? fallbackBody ?? "(leerer Body)");
  const contentType = ex?.headers?.["content-type"] || "";
  const transportTag = ex?.transport === "live_http" ? "Live HTTP" : "In-Process";
  const reqLine = ex
    ? `[${transportTag}] ${ex.method} ${ex.url} · Account: ${ex.session}${ex.request_body ? ` · Body: ${ex.request_body}` : ""}`
    : "Reale Handler-Response";
  const curlHtml = ex?.curl_cmd
    ? `<div class="curl-bar"><code class="curl-code">${escapeHtml(ex.curl_cmd)}</code></div>`
    : "";

  return `
    <details class="api-check-exchange" ${defaultOpen ? "open" : ""}>
      <summary>
        <span>↳ Response: <strong>${escapeHtml(ex ? `${ex.method} ${ex.url}` : result.component)}</strong>${contentType ? ` (${escapeHtml(contentType.split(";")[0])})` : ""}</span>
        ${status ? `<span class="pill ${statusCls}">HTTP ${status} · ${ex.duration_ms ?? result.duration_ms}ms</span>` : ""}
      </summary>
      <div class="api-exchange-meta">
        <span>${escapeHtml(reqLine)}</span>
      </div>
      ${curlHtml}
      <pre class="api-response-pre compact">${escapeHtml(formattedBody || "(leerer Body)")}</pre>
    </details>
  `;
}

function renderApiView() {
  if (!activeApiRoute || !engineState || !elApiViewBody) return;
  const api =
    (engineState.spec.api_routes || []).find((r) => r.file_path === activeApiRoute.file_path) ||
    activeApiRoute;

  const methods = api.methods || [];
  const httpContracts = (engineState.spec.http_contracts || []).filter(
    (h) => h.path === api.route || h.location?.file === api.file_path
  );
  const driftDiags = (engineState.model_report?.diagnostics || []).filter(
    (d) =>
      String(d.code || "").startsWith("VE_DRIFT_") &&
      (String(d.message || "").includes(api.route) ||
        String(d.message || "").includes(api.file_path) ||
        d.location?.file === api.file_path)
  );
  const callers = (engineState.spec.ui_components || []).filter(
    (c) =>
      c.is_exported &&
      (c.extracted_ui?.fetch_calls || []).some((f) => f.url === api.route || f.url.startsWith(`${api.route}?`))
  );
  const declaredEffects = (engineState.spec.functions || []).filter((f) => {
    const t = String(f.member_target || f.name || "").trim();
    return t.endsWith(` ${api.route}`) || t === api.route;
  });
  const apiResults = (engineState.api_report?.results || []).filter(
    (r) =>
      (r.observed?.route || "").toLowerCase() === api.file_path.toLowerCase() ||
      (r.component || "").includes(api.route)
  );

  // Header badges & identity
  if (elApiViewMethods) {
    elApiViewMethods.innerHTML = [
      ...methods.map((m) => `<span class="micro-tag http-${m.toLowerCase()}">${escapeHtml(m)}</span>`),
      api.requires_auth
        ? `<span class="micro-tag verified">🔒 Auth-Guard</span>`
        : `<span class="micro-tag">Public</span>`,
      api.has_rate_limit ? `<span class="micro-tag">Rate-Limit</span>` : "",
      api.uses_validation ? `<span class="micro-tag">Validierung</span>` : "",
      httpContracts.length > 0 ? `<span class="micro-tag verified">@http Contract</span>` : "",
    ].join("");
  }
  if (elApiViewRoute) elApiViewRoute.textContent = api.route;
  if (elApiViewFile) elApiViewFile.textContent = api.file_path;

  // Build planned + executed test specs so user ALWAYS sees what is being tested!
  const plannedChecks = [];
  for (const hc of httpContracts) {
    for (const c of hc.cases || []) {
      const id = `api::${hc.method} ${hc.path}::${c.name}`;
      const executed = apiResults.find((r) => r.scenario_id === id);
      const expectations = [
        `HTTP ${c.expected_status}`,
        hc.within_ms ? `≤ ${hc.within_ms}ms` : null,
        ...(c.expected_json_fields || []).map((f) => `json.${f}`),
        ...(c.expected_body_contains || []).map((s) => `enthält "${s}"`),
      ]
        .filter(Boolean)
        .join(" · ");
      plannedChecks.push({
        title: `${hc.method} ${hc.path} · @http ${c.name}`,
        desc: `${c.request_body ? `Request: ${c.request_body} → ` : ""}Erwartet: ${expectations}`,
        executed,
      });
    }
  }
  const configuredAccounts = (projectConfig?.accounts || engineState?.config?.accounts || []).filter((a) => a.enabled !== false);
  const authAccounts = configuredAccounts.filter((a) => a.auth !== "none" && a.role !== "guest");
  for (const m of methods) {
    const hasExplicit = httpContracts.some((hc) => hc.method.toUpperCase() === m.toUpperCase());
    if (api.requires_auth) {
      if (!hasExplicit) {
        const id = `api::${m} ${api.route}::auth_guard`;
        plannedChecks.push({
          title: `${m} ${api.route} · Auth-Guard (Guest → 401/403)`,
          desc: `Ruft ${m} ohne Session (Guest) auf und beweist, dass unauthentifizierter Zugriff blockiert wird.`,
          executed: apiResults.find((r) => r.scenario_id === id),
        });
      }
      if (m.toUpperCase() === "GET") {
        for (const acc of authAccounts) {
          const id = `api::${m} ${api.route}::account_${acc.id}`;
          const envSt = (liveAuthStatus?.accounts || []).find((a) => a.id === acc.id);
          const envNote = envSt && !envSt.env_ready && !envSt.logged_in
            ? ` (⚠ fehlt in .env: ${(envSt.missing_envs || []).join(", ")})`
            : "";
          plannedChecks.push({
            title: `${m} ${api.route} · Account: ${acc.label} (${acc.role})`,
            desc: `Prüft authentifizierten Zugriff für konfigurierten Account „${acc.label}“ (${acc.id})${envNote}.`,
            executed: apiResults.find((r) => r.scenario_id === id),
          });
        }
      }
    } else if (!hasExplicit) {
      const kind = m === "GET" ? "smoke_get" : "malformed_input";
      const id = `api::${m} ${api.route}::${kind}`;
      plannedChecks.push({
        title: `${m} ${api.route} · ${kind === "smoke_get" ? "Public Smoke-Check" : "Malformed-Input-Guard"}`,
        desc:
          kind === "smoke_get"
            ? `Ruft ${m} auf und prüft deterministische HTTP-Antwort ohne 500-Absturz.`
            : `Sendet ungültiges JSON an ${m} und prüft saubere Fehlerbehandlung.`,
        executed: apiResults.find((r) => r.scenario_id === id),
      });
    }
  }

  // 1. Drift & Unmistakably Read-Only Static Analysis Strip (NO input-like recessed boxes!)
  const driftInlineHtml =
    driftDiags.length === 0
      ? `<span class="ro-status-ok">✓ 0 Drift — Methoden, Statuscodes &amp; JSON-Felder konsistent</span>`
      : `<span class="ro-status-err">${driftDiags.length} Drift-Hinweise</span>`;
  const driftDetailBox =
    driftDiags.length > 0
      ? `<div class="drift-alert-box ${driftDiags.some((d) => d.severity === "error") ? "error" : ""}"><strong>${driftDiags.length} Contract-Drift-Hinweise:</strong><ul class="status-row-checks">${driftDiags
          .map((d) => `<li class="${d.severity === "error" ? "fail" : ""}"><strong>${escapeHtml(d.code)}</strong>: ${escapeHtml(d.message)}</li>`)
          .join("")}</ul></div>`
      : "";

  const callersHtml =
    callers.length > 0
      ? callers
          .map(
            (c) =>
              `<button type="button" class="inline-jump-link" data-api-jump-comp="${escapeHtml(c.name)}" data-api-jump-file="${escapeHtml(c.module_path)}">&lt;${escapeHtml(c.name)} /&gt; ↗</button>`
          )
          .join(" ")
      : `<span class="ro-muted">Kein direkter Client-<code>fetch()</code>-Aufrufer</span>`;

  const effectsHtml =
    declaredEffects.length > 0
      ? declaredEffects
          .map((ef) => {
            const outs = (ef.returns?.outcomes || []).map((o) => o.name).join(", ");
            return `<code class="ro-token">${escapeHtml(ef.name)}${outs ? `: ${escapeHtml(outs)}` : ""}</code>`;
          })
          .join(" ")
      : `<span class="ro-muted">—</span>`;

  // 2. Automated Checks Section
  const checksRowsHtml = plannedChecks
    .map((chk) => {
      const r = chk.executed;
      const stateCls = r ? (r.passed ? "pass" : "fail") : "ready";
      const pill = r
        ? r.passed
          ? `<span class="pill pill-pass">PASS · ${r.duration_ms}ms</span>`
          : `<span class="pill pill-fail">FAIL</span>`
        : `<span class="pill pill-neutral">Bereit</span>`;
      const detailsList = r
        ? `<ul class="status-row-checks">${(r.checks || [])
            .map((c) => renderCheckItemHtml(c))
            .join("")}</ul>${renderHttpExchangeHtml(r, true)}`
        : "";
      return `
        <div class="status-row ${stateCls}">
          <div class="status-row-main">
            <div class="status-row-id">
              <span class="status-row-name">${escapeHtml(chk.title)}</span>
              <span class="status-row-path">${escapeHtml(chk.desc)}</span>
            </div>
            <div class="status-row-right">${pill}</div>
          </div>
          ${detailsList}
        </div>
      `;
    })
    .join("");

  // 3. Interactive Request Runner (distinct elevated interactive console surface)
  const lastResp = apiInvokeResults[api.file_path] || null;
  const httpEngineCfg = getHttpEngineConfig();
  const defaultTesterMode = httpEngineCfg?.mode === "live_http" ? "live" : "live";
  const draft = apiTesterDrafts[api.file_path] || {
    mode: defaultTesterMode,
    method: methods[0] || "GET",
    session: configuredAccounts[0]?.id || "guest",
    url: buildApiUrlFromParams(api.route, {}, {}),
    body: "{}",
    pathValues: {},
    queryValuesByMethod: {},
    bodyValuesByMethod: {},
    urlTouchedByMethod: {},
    bodyTouchedByMethod: {},
  };
  apiTesterDrafts[api.file_path] = draft;
  const methodSchemas = api.method_schemas || [];
  const activeMethodSchema =
    methodSchemas.find((ms) => String(ms.method).toUpperCase() === String(draft.method).toUpperCase()) ||
    methodSchemas[0] ||
    null;
  ensureMethodDraftParams(draft, api, activeMethodSchema);

  const runtimeName = engineState?.spec?.runtime?.name || "Runtime";
  const schemaMethodTabsHtml =
    methods.length > 1
      ? `<div class="schema-method-tabs" role="tablist" aria-label="HTTP-Methode für Schema">${methods
          .map(
            (m) =>
              `<button type="button" class="schema-method-tab ${m === draft.method ? "active" : ""}" data-schema-method="${escapeHtml(m)}">${escapeHtml(m)}</button>`
          )
          .join("")}</div>`
      : `<span class="micro-tag http-${(draft.method || "get").toLowerCase()}">${escapeHtml(draft.method || "GET")}</span>`;

  const formatParamBadges = (list) =>
    list && list.length > 0
      ? list
          .map(
            (p) =>
              `<span class="schema-param-token"><strong>${escapeHtml(p.name)}</strong><span class="schema-param-ty">: ${escapeHtml(p.ty)}</span>${p.required ? `<span class="schema-req" title="Erforderlich">*</span>` : ""}</span>`
          )
          .join(" ")
      : `<span class="ro-muted">Keine</span>`;

  const responsesListHtml =
    activeMethodSchema?.responses?.length > 0
      ? activeMethodSchema.responses
          .map((resp) => {
            const stCls = resp.status >= 200 && resp.status < 300 ? "pill-pass" : resp.status >= 500 ? "pill-fail" : "pill-warn";
            const fieldsStr =
              resp.fields?.length > 0
                ? `{ ${resp.fields.map((f) => `${f.name}: ${f.ty}`).join(", ")} }`
                : resp.status === 200
                  ? "(JSON / Array)"
                  : "(kein Body)";
            const errNote = resp.error_example ? ` · "${resp.error_example}"` : "";
            return `<div class="schema-resp-row"><span class="pill ${stCls}">${resp.status}</span><code class="ro-token">${escapeHtml(fieldsStr)}</code>${errNote ? `<span class="ro-muted">${escapeHtml(errNote)}</span>` : ""}</div>`;
          })
          .join("")
      : `<span class="mono-text">${escapeHtml((api.observed_statuses || []).join(", ") || "200")}</span>`;

  const pathParams = activeMethodSchema?.path_params || [];
  const queryParams = activeMethodSchema?.query_params || [];
  const bodyFields = activeMethodSchema?.body_fields || [];
  const curQueryVals = draft.queryValuesByMethod[draft.method] || {};
  const curBodyVals = draft.bodyValuesByMethod[draft.method] || {};
  const hasRunnerParams = pathParams.length > 0 || queryParams.length > 0 || (bodyFields.length > 0 && draft.method !== "GET" && draft.method !== "HEAD");

  const runnerParamsHtml = hasRunnerParams
    ? `<div class="runner-params-panel">
        ${
          pathParams.length > 0
            ? `<div class="runner-param-group">
                <span class="runner-auth-label">Path-Parameter</span>
                <div class="runner-param-grid">
                  ${pathParams
                    .map(
                      (p) => `<label class="runner-param-field">
                        <span>${escapeHtml(p.name)} <em>${escapeHtml(p.ty)}${p.required ? " *" : ""}</em></span>
                        <input class="api-tester-input" type="${p.ty === "number" ? "number" : "text"}" data-param-kind="path" data-param-name="${escapeHtml(p.name)}" value="${escapeHtml(draft.pathValues[p.name] ?? "")}" placeholder="${escapeHtml(p.example || "")}" />
                      </label>`
                    )
                    .join("")}
                </div>
              </div>`
            : ""
        }
        ${
          queryParams.length > 0
            ? `<div class="runner-param-group">
                <span class="runner-auth-label">Query-Parameter</span>
                <div class="runner-param-grid">
                  ${queryParams
                    .map(
                      (p) => `<label class="runner-param-field">
                        <span>?${escapeHtml(p.name)} <em>${escapeHtml(p.ty)}${p.required ? " *" : ""}</em></span>
                        <input class="api-tester-input" type="${p.ty === "number" ? "number" : "text"}" data-param-kind="query" data-param-name="${escapeHtml(p.name)}" value="${escapeHtml(curQueryVals[p.name] ?? "")}" placeholder="${escapeHtml(p.example || "leer = weglassen")}" />
                      </label>`
                    )
                    .join("")}
                </div>
              </div>`
            : ""
        }
        ${
          bodyFields.length > 0 && draft.method !== "GET" && draft.method !== "HEAD"
            ? `<div class="runner-param-group">
                <span class="runner-auth-label">JSON Body-Felder</span>
                <div class="runner-param-grid">
                  ${bodyFields
                    .map(
                      (f) => `<label class="runner-param-field">
                        <span>${escapeHtml(f.name)} <em>${escapeHtml(f.ty)}${f.required ? " *" : ""}</em></span>
                        <input class="api-tester-input" type="${f.ty === "number" ? "number" : "text"}" data-param-kind="body" data-param-name="${escapeHtml(f.name)}" value="${escapeHtml(curBodyVals[f.name] ?? "")}" placeholder="${escapeHtml(f.example || "")}" />
                      </label>`
                    )
                    .join("")}
                </div>
              </div>`
            : ""
        }
      </div>`
    : "";

  const isLiveMode = draft.mode === "live";
  const authPluginId = projectConfig?.plugins?.auth?.plugin || liveAuthStatus?.active_auth_plugin || "better-auth";

  const accountStatusMap = new Map((liveAuthStatus?.accounts || []).map((a) => [a.id, a]));
  const accountOptionsHtml = configuredAccounts
    .map((acc) => {
      const st = accountStatusMap.get(acc.id);
      let suffix = "";
      if (isLiveMode && acc.auth !== "none" && acc.role !== "guest") {
        if (st?.logged_in) suffix = ` (✓ ${st.session_email || "aktiv"})`;
        else if (st?.env_ready) suffix = ` (Auto-Login .env)`;
        else suffix = ` (⚠ .env fehlt)`;
      }
      return `<option value="${escapeHtml(acc.id)}" ${draft.session === acc.id ? "selected" : ""}>${escapeHtml(acc.label)}${escapeHtml(suffix)}</option>`;
    })
    .join("");

  const liveAuthSummaryHtml = isLiveMode
    ? `<div class="runner-auth-strip">
        <span class="runner-auth-label">Auth-Plugin</span>
        <span class="micro-tag verified">${escapeHtml(authPluginId)}</span>
        <span class="runner-auth-label">Accounts</span>
        ${configuredAccounts
          .map((acc) => {
            const st = accountStatusMap.get(acc.id);
            if (acc.auth === "none" || acc.role === "guest") return `<span class="micro-tag">${escapeHtml(acc.label)}</span>`;
            if (st?.logged_in) return `<span class="micro-tag verified">✓ ${escapeHtml(acc.label)} (${escapeHtml(st.session_app_role || acc.role)})</span>`;
            if (st?.env_ready) return `<span class="micro-tag rsc">${escapeHtml(acc.label)} (.env bereit)</span>`;
            return `<span class="micro-tag http-post">⚠ ${escapeHtml(acc.label)} (.env fehlt)</span>`;
          })
          .join("")}
        <button type="button" class="link-btn" id="btn-api-manage-accounts" style="margin-left:auto;">Auth &amp; Accounts verwalten →</button>
      </div>`
    : "";

  const respHtml = lastResp
    ? lastResp.ok
      ? `
        <div class="api-response-box">
          <div class="api-response-head">
            <span><strong>${escapeHtml(lastResp.method)}</strong> ${escapeHtml(lastResp.url)} · ${
              lastResp.mode === "live"
                ? `<span class="micro-tag verified">Live HTTP · Account: ${escapeHtml(lastResp.account_id || lastResp.session || draft.session)}</span>`
                : `<span class="micro-tag">In-Process (ohne DB) · Account: ${escapeHtml(lastResp.account_id || lastResp.session)}</span>`
            }</span>
            <span class="pill ${lastResp.status >= 200 && lastResp.status < 300 ? "pill-pass" : lastResp.status >= 500 ? "pill-fail" : "pill-warn"}">HTTP ${lastResp.status} · ${lastResp.durationMs}ms</span>
          </div>
          ${lastResp.curl_cmd ? `<div class="curl-bar"><code class="curl-code">${escapeHtml(lastResp.curl_cmd)}</code></div>` : ""}
          <pre class="api-response-pre">${escapeHtml(lastResp.json ? JSON.stringify(lastResp.json, null, 2) : (lastResp.text || "(leerer Body)"))}</pre>
        </div>
        ${
          lastResp.mode === "in_process"
            ? `<div class="mono-muted" style="margin-top:6px;">ℹ In-Process-Modus führt <code>route.ts</code> ohne laufende Datenbank aus (keine künstlichen Seed-Daten). Für echte DB-Daten oben auf <strong>Live HTTP</strong> stellen.</div>`
            : ""
        }`
      : `<div class="drift-alert-box ${lastResp.unreachable || lastResp.needs_login ? "" : "error"}"><strong>${lastResp.needs_login ? "Account nicht eingeloggt:" : lastResp.unreachable ? "Backend nicht erreichbar:" : "Ausführungsfehler:"}</strong> ${escapeHtml(lastResp.error || "Unbekannter Fehler")}</div>`
    : `<div class="runner-empty-note">${
        isLiveMode
          ? `Sendet einen echten HTTP-Request (curl/fetch) an <code>${escapeHtml(apiLiveBaseUrl)}</code> über das aktive Auth-Plugin (<code>${escapeHtml(authPluginId)}</code>).`
          : `Führt <code>${escapeHtml(api.file_path)}</code> in-process ohne Datenbank aus.`
      }</div>`;

  elApiViewBody.innerHTML = `
    <!-- 1. Flat, borderless Read-Only API Schema & Static Analysis (clearly non-interactive!) -->
    <section class="api-readonly-section" aria-label="API-Schema und statische Analyse (nur lesend)">
      <div class="section-meta-row">
        <div style="display:flex;align-items:center;gap:10px;flex-wrap:wrap;">
          <span class="section-kicker">API-Schema · Nur lesend (${escapeHtml(runtimeName)})</span>
          ${schemaMethodTabsHtml}
        </div>
        ${driftInlineHtml}
      </div>
      ${driftDetailBox}
      <dl class="readonly-kv-strip">
        ${
          pathParams.length > 0
            ? `<div class="kv-item"><dt>Path-Parameter</dt><dd>${formatParamBadges(pathParams)}</dd></div>`
            : ""
        }
        <div class="kv-item">
          <dt>Query-Parameter</dt>
          <dd>${formatParamBadges(queryParams)}</dd>
        </div>
        ${
          draft.method !== "GET" && draft.method !== "HEAD"
            ? `<div class="kv-item"><dt>Request-Body-Schema</dt><dd>${formatParamBadges(bodyFields)}</dd></div>`
            : ""
        }
        <div class="kv-item">
          <dt>UI-Aufrufer</dt>
          <dd>${callersHtml}</dd>
        </div>
        <div class="kv-item">
          <dt>@effect-Verträge</dt>
          <dd>${effectsHtml}</dd>
        </div>
      </dl>
      <div class="schema-responses-strip">
        <span class="kv-label-inline">Responses (${escapeHtml(draft.method)}):</span>
        <div class="schema-resp-list">${responsesListHtml}</div>
      </div>
    </section>

    <!-- 2. Interactive Request Runner (distinct elevated interactive console surface) -->
    <section class="api-runner-surface" aria-label="Interaktiver Request-Runner">
      <div class="api-runner-head">
        <div>
          <span class="api-runner-title">Interaktiver Request-Runner</span>
          <span class="api-runner-sub">Parameter ausfüllen, Request gegen die Route senden und echte Antwort inspizieren</span>
        </div>
      </div>
      <div class="api-tester-controls">
        <select id="api-test-mode" class="api-tester-select" title="Ausführungsziel">
          <option value="live" ${draft.mode === "live" ? "selected" : ""}>Live HTTP (curl/fetch)</option>
          <option value="in_process" ${draft.mode === "in_process" ? "selected" : ""}>In-Process (ohne DB)</option>
        </select>
        <select id="api-test-method" class="api-tester-select">
          ${methods.map((m) => `<option value="${escapeHtml(m)}" ${m === draft.method ? "selected" : ""}>${escapeHtml(m)}</option>`).join("")}
        </select>
        <select id="api-test-session" class="api-tester-select" title="Konfigurierter Test-Account aus auon.config.json">
          ${accountOptionsHtml}
        </select>
        <input id="api-test-baseurl" class="api-tester-input ${isLiveMode ? "" : "hidden"}" style="flex: 0 1 180px;" type="text" value="${escapeHtml(apiLiveBaseUrl)}" placeholder="http://localhost:3000" title="URL deines laufenden Backends" />
        <input id="api-test-url" class="api-tester-input" type="text" value="${escapeHtml(draft.url)}" placeholder="/api/..." />
        <button id="btn-api-invoke-live" type="button" class="btn btn-primary btn-small">▶ Request senden</button>
      </div>
      ${runnerParamsHtml}
      ${liveAuthSummaryHtml}
      <textarea id="api-test-body" class="api-tester-textarea ${draft.method === "GET" || draft.method === "HEAD" ? "hidden" : ""}" placeholder='{"key": "value"}'>${escapeHtml(draft.body)}</textarea>
      <div id="api-test-response">${respHtml}</div>
    </section>

    <!-- 3. Automated Verification Checks for this Route -->
    <section class="api-checks-section" aria-label="Automatisierte Routen-Prüfungen">
      <div class="api-card-head">
        <div>
          <span class="api-card-title">Automatisierte Checks (${plannedChecks.length})</span>
          <span class="api-checks-hint">${
            httpContracts.length > 0
              ? "Explizite @http-Verträge + Account- &amp; Guard-Prüfungen"
              : "Automatische Guard-, Account- &amp; Smoke-Checks (kein expliziter @http-Vertrag)"
          }</span>
        </div>
        <span class="micro-tag">${httpEngineCfg?.mode === "live_http" ? `Live HTTP (${escapeHtml(httpEngineCfg.base_url || apiLiveBaseUrl)})` : "In-Process (ohne DB)"}</span>
      </div>
      <div class="api-checks-list">
        ${checksRowsHtml || `<div class="empty-hint">Keine automatisierten Checks für diese Route.</div>`}
      </div>
    </section>
  `;

  for (const b of elApiViewBody.querySelectorAll("[data-api-jump-comp]")) {
    b.addEventListener("click", () => {
      selectComponentEntry(b.dataset.apiJumpComp, b.dataset.apiJumpFile);
    });
  }

  document.getElementById("btn-api-manage-accounts")?.addEventListener("click", () => {
    switchGlobalView("settings", { settingsTab: "auth" });
  });

  const selMode = document.getElementById("api-test-mode");
  const selMethod = document.getElementById("api-test-method");
  const selSession = document.getElementById("api-test-session");
  const inpBaseUrl = document.getElementById("api-test-baseurl");
  const inpUrl = document.getElementById("api-test-url");
  const txtBody = document.getElementById("api-test-body");
  selMode?.addEventListener("change", () => {
    draft.mode = selMode.value;
    renderApiView();
  });
  for (const mBtn of elApiViewBody.querySelectorAll("[data-schema-method]")) {
    mBtn.addEventListener("click", () => {
      draft.method = mBtn.dataset.schemaMethod;
      renderApiView();
    });
  }
  selMethod?.addEventListener("change", () => {
    draft.method = selMethod.value;
    renderApiView();
  });
  for (const pInp of elApiViewBody.querySelectorAll("[data-param-kind]")) {
    pInp.addEventListener("input", () => {
      const kind = pInp.dataset.paramKind;
      const name = pInp.dataset.paramName;
      if (kind === "path") {
        draft.pathValues[name] = pInp.value;
        draft.urlTouchedByMethod[draft.method] = false;
        draft.url = buildApiUrlFromParams(api.route, draft.pathValues, draft.queryValuesByMethod[draft.method]);
        if (inpUrl) inpUrl.value = draft.url;
      } else if (kind === "query") {
        draft.queryValuesByMethod[draft.method][name] = pInp.value;
        draft.urlTouchedByMethod[draft.method] = false;
        draft.url = buildApiUrlFromParams(api.route, draft.pathValues, draft.queryValuesByMethod[draft.method]);
        if (inpUrl) inpUrl.value = draft.url;
      } else if (kind === "body") {
        draft.bodyValuesByMethod[draft.method][name] = pInp.value;
        draft.bodyTouchedByMethod[draft.method] = false;
        draft.body = buildBodyJsonFromSchemaFields(bodyFields, draft.bodyValuesByMethod[draft.method]);
        if (txtBody) txtBody.value = draft.body;
      }
    });
  }
  selSession?.addEventListener("change", () => { draft.session = selSession.value; });
  inpBaseUrl?.addEventListener("input", () => { apiLiveBaseUrl = inpBaseUrl.value; });
  inpUrl?.addEventListener("input", () => {
    draft.url = inpUrl.value;
    draft.urlTouchedByMethod[draft.method] = true;
  });
  txtBody?.addEventListener("input", () => {
    draft.body = txtBody.value;
    draft.bodyTouchedByMethod[draft.method] = true;
  });

  const btnInvoke = document.getElementById("btn-api-invoke-live");
  if (btnInvoke) {
    btnInvoke.addEventListener("click", async () => {
      const mode = selMode?.value || draft.mode;
      const method = selMethod?.value || draft.method;
      const accountId = selSession?.value || draft.session;
      const baseUrl = inpBaseUrl?.value || apiLiveBaseUrl;
      const url = inpUrl?.value || draft.url;
      const body = txtBody?.value || "";
      draft.mode = mode;
      draft.method = method;
      draft.session = accountId;
      apiLiveBaseUrl = baseUrl;
      draft.url = url;
      draft.body = body;
      btnInvoke.disabled = true;
      btnInvoke.textContent = "Führe aus…";
      try {
        const res = await fetch("/api/invoke-api", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            mode,
            base_url: baseUrl,
            file_path: api.file_path,
            route: api.route,
            method,
            account_id: accountId,
            session: accountId,
            url,
            body: method === "GET" || method === "HEAD" ? "" : body,
          }),
        });
        const invData = await res.json();
        if (invData.live_auth) {
          liveAuthStatus = invData.live_auth;
          updatePluginBadges();
        }
        apiInvokeResults[api.file_path] = { ...invData, account_id: accountId, session: accountId };
      } catch (err) {
        apiInvokeResults[api.file_path] = { ok: false, error: err?.message || String(err) };
      }
      renderApiView();
    });
  }
}

function getHttpEngineConfig() {
  const engines = projectConfig?.plugins?.engines || engineState?.config?.plugins?.engines || [];
  return engines.find((e) => e.kind === "http-api" || e.id === "http-api") || null;
}

async function refreshDiscoveredBrowserRoutes() {
  try {
    const res = await fetch("/api/browser/discovered-routes");
    if (!res.ok) return;
    const data = await res.json();
    if (data?.routes && typeof data.routes === "object") {
      discoveredBrowserRoutes = data.routes;
      // Update untouched runner drafts with newly discovered real IDs/slugs
      for (const [k, d] of Object.entries(browserRunnerDrafts)) {
        if (d && d.routePattern && discoveredBrowserRoutes[d.routePattern] && !d.routeTouched) {
          d.route = discoveredBrowserRoutes[d.routePattern];
        }
      }
    }
  } catch {}
}

function getBrowserEngineConfig() {
  const engines = projectConfig?.plugins?.engines || engineState?.config?.plugins?.engines || [];
  return engines.find((e) => e.kind === "browser") || null;
}

function getLiveBrowserStories() {
  return (engineState?.spec?.stories || []).filter((s) => s.target_kind === "page");
}

function openBrowserStoryView(story) {
  openBrowserView({
    kind: "story",
    id: story.id,
    title: story.title,
    route: story.target,
    file_path: `story::${story.id}`,
    target_file: story.target_file || story.target,
    is_async_rsc: false,
    story,
  });
}

function materializeBrowserRouteForUi(routePattern) {
  const bCfg = getBrowserEngineConfig();
  if (bCfg?.route_params && bCfg.route_params[routePattern]) {
    return bCfg.route_params[routePattern];
  }
  if (discoveredBrowserRoutes && discoveredBrowserRoutes[routePattern]) {
    return discoveredBrowserRoutes[routePattern];
  }
  let out = String(routePattern || "/");
  out = out.replace(/\[lang\]|\[locale\]/gi, "en");
  out = out.replace(/\[\[\.\.\.[^\]]+\]\]/g, "");
  out = out.replace(/\[\.\.\.[^\]]+\]/g, "sample");
  out = out.replace(/\[([^\]]+)\]/g, (_m, name) => {
    const low = String(name).toLowerCase();
    if (low === "page") return "2";
    if (low.includes("pinyin")) return "hao3";
    if (low.includes("character")) return "好";
    if (low.includes("letter")) return "a";
    if (low.includes("query")) return "ni";
    if (low === "level") return "1";
    if (low.includes("level") || low.includes("slug")) return "hsk-1";
    if (low.endsWith("id") || low === "id") return "1";
    return "sample";
  });
  return out.replace(/\/+/g, "/") || "/";
}

function openBrowserView(pageSpec) {
  activeBrowserTarget = pageSpec;
  lastVisitedBrowserTarget = pageSpec;
  activeApiRoute = null;
  activeStory = null;
  storyStepStates = {};
  pendingNav = null;
  activeGlobalView = "workbench";
  statusViewOpen = false;
  settingsViewOpen = false;
  if (activeEngineTab !== "browser") {
    setEngineTab("browser", false);
  }
  hideStageLoader();
  hideStageBanner();
  elGate.classList.add("hidden");
  renderStoryRunnerCard();
  syncLayoutChrome();
  renderExplorer();
  renderBrowserView();
  syncPermalink("push");
}

function renderBrowserNetworkRowsHtml(requests) {
  const all = Array.isArray(requests) ? requests : [];
  const filtered = all.filter((n) => {
    if (browserNetFilter === "app") {
      return n.resource_type === "document" || n.resource_type === "fetch" || n.resource_type === "xhr" || n.state === "error" || (n.status || 0) >= 400;
    }
    if (browserNetFilter === "errors") {
      return n.state === "error" || (n.status || 0) >= 400;
    }
    return true;
  });
  if (filtered.length === 0) {
    return `<div class="ro-muted">${all.length === 0 ? "Warte auf Netzwerk-Requests…" : "Keine Requests für diesen Filter."}</div>`;
  }
  return filtered
    .map((n) => {
      const isPending = n.state === "pending" || n.status === null || n.status === undefined;
      const isErr = n.state === "error" || (n.status || 0) >= 500 || n.status === 0;
      const isWarn = !isErr && (n.status || 0) >= 400;
      const cls = isPending ? "pending" : isErr ? "err" : isWarn ? "warn" : "ok";
      const statusTxt = isPending ? "⟳ pending" : n.status === 0 ? "ERR" : String(n.status);
      const durTxt = n.duration_ms != null ? `${n.duration_ms}ms` : "…";
      return `<div class="browser-net-row ${cls}">
        <span class="browser-net-status ${cls}">${escapeHtml(statusTxt)}</span>
        <span class="browser-net-method">${escapeHtml(n.method || "GET")}</span>
        <span class="browser-net-path" title="${escapeHtml(n.path || "")}">${escapeHtml(n.path || "")}</span>
        <span class="browser-net-type">${escapeHtml(n.resource_type || "")}</span>
        <span class="browser-net-dur">${escapeHtml(durTxt)}</span>
      </div>`;
    })
    .join("");
}

function renderBrowserNetworkPanelHtml(requests, isLive) {
  const all = Array.isArray(requests) ? requests : [];
  const pendingCount = all.filter((n) => n.state === "pending" || n.status == null).length;
  const errCount = all.filter((n) => n.state === "error" || (n.status || 0) >= 400).length;
  const appCount = all.filter((n) => n.resource_type === "document" || n.resource_type === "fetch" || n.resource_type === "xhr" || n.state === "error" || (n.status || 0) >= 400).length;
  return `
    <details class="api-check-exchange" id="br-net-details" open>
      <summary>
        <span>Chrome-Netzwerktab (${all.length}${pendingCount > 0 ? ` · ${pendingCount} aktiv` : ""})</span>
        <span class="tab-count">${errCount} Fehler</span>
      </summary>
      <div class="browser-net-toolbar">
        <button type="button" class="filter-chip ${browserNetFilter === "all" ? "active" : ""}" data-br-net-filter="all">Alle ${all.length}</button>
        <button type="button" class="filter-chip ${browserNetFilter === "app" ? "active" : ""}" data-br-net-filter="app">Doc / Fetch / XHR ${appCount}</button>
        <button type="button" class="filter-chip ${browserNetFilter === "errors" ? "active" : ""}" data-br-net-filter="errors">Fehler ${errCount}</button>
      </div>
      <div class="browser-log-list" id="br-net-rows">${renderBrowserNetworkRowsHtml(all)}</div>
    </details>
  `;
}

function renderBrowserConsoleRowsHtml(logs) {
  const arr = Array.isArray(logs) ? logs : [];
  if (arr.length === 0) return `<div class="ro-muted">0 Konsolen-Ausgaben.</div>`;
  return arr
    .map(
      (c) => `<div class="browser-log-row ${c.type === "error" ? "err" : c.type === "warning" ? "warn" : ""}">
        <span>[${escapeHtml(c.type)}] ${escapeHtml(c.text)}</span>
      </div>`
    )
    .join("");
}

function bindBrowserNetFilters(filePath) {
  for (const btn of document.querySelectorAll("[data-br-net-filter]")) {
    btn.addEventListener("click", () => {
      browserNetFilter = btn.dataset.brNetFilter;
      const liveJob = browserLiveJobs[filePath];
      const reqs = liveJob ? liveJob.network_requests : browserRunResults[filePath]?.network_requests || [];
      for (const b of document.querySelectorAll("[data-br-net-filter]")) {
        b.classList.toggle("active", b.dataset.brNetFilter === browserNetFilter);
      }
      const rowsEl = document.getElementById("br-net-rows");
      if (rowsEl) rowsEl.innerHTML = renderBrowserNetworkRowsHtml(reqs);
    });
  }
}

function renderLiveBrowserViewHtml(job) {
  const sec = ((job.elapsed_ms || 0) / 1000).toFixed(1);
  const doneReq = Math.max(0, (job.total_requests || 0) - (job.pending_count || 0));
  return `
    <div class="browser-result-grid" id="br-live-grid" data-live-job="${escapeHtml(job.job_id)}">
      <div class="browser-shot-frame live">
        <div class="browser-shot-bar">
          <span class="browser-live-dot" aria-hidden="true"></span>
          <span class="browser-shot-url" id="br-live-url" title="${escapeHtml(job.url || "")}">${escapeHtml(job.url || "")}</span>
          <span class="micro-tag" id="br-live-phase">${escapeHtml(job.phase || "Lädt…")}</span>
          <span class="pill pill-info" id="br-live-timer">LIVE · ${sec}s · ${doneReq}/${job.total_requests || 0} Req</span>
        </div>
        <div class="browser-live-stage" id="br-live-stage">
          ${
            job.live_frame_url
              ? `<img id="br-live-img" data-frame-seq="${job.frame_seq || 0}" src="${escapeHtml(job.live_frame_url)}?seq=${job.frame_seq || 0}&t=${Date.now()}" alt="Live Chromium Stream" class="browser-shot-img" />`
              : `<div class="browser-live-placeholder"><span class="stage-spinner"></span><span>Starte echtes Chromium &amp; warte auf ersten Paint…</span></div>`
          }
        </div>
      </div>

      <div class="browser-details-col">
        ${renderBrowserNetworkPanelHtml(job.network_requests || [], true)}
        <details class="api-check-exchange" id="br-console-details" ${(job.console_logs || []).some((c) => c.type === "error") ? "open" : ""}>
          <summary>
            <span id="br-console-summary">Browser-Konsole (${(job.console_logs || []).length})</span>
            <span class="tab-count" id="br-console-errs">${(job.console_logs || []).filter((c) => c.type === "error").length} Errors</span>
          </summary>
          <div class="browser-log-list" id="br-console-rows">${renderBrowserConsoleRowsHtml(job.console_logs || [])}</div>
        </details>
      </div>
    </div>
  `;
}

function patchLiveBrowserViewInPlace(filePath, job) {
  if (!activeBrowserTarget || activeBrowserTarget.file_path !== filePath) return;
  const grid = document.getElementById("br-live-grid");
  if (!grid || grid.dataset.liveJob !== job.job_id) {
    const outEl = document.getElementById("browser-run-output");
    if (outEl) {
      outEl.innerHTML = renderLiveBrowserViewHtml(job);
      bindBrowserNetFilters(filePath);
    }
    return;
  }

  const sec = ((job.elapsed_ms || 0) / 1000).toFixed(1);
  const doneReq = Math.max(0, (job.total_requests || 0) - (job.pending_count || 0));
  const elUrl = document.getElementById("br-live-url");
  const elPhase = document.getElementById("br-live-phase");
  const elTimer = document.getElementById("br-live-timer");
  if (elUrl && job.url) elUrl.textContent = job.url;
  if (elPhase && job.phase) elPhase.textContent = job.phase;
  if (elTimer) elTimer.textContent = `LIVE · ${sec}s · ${doneReq}/${job.total_requests || 0} Req`;

  // Update live JPEG frame ONLY when frame_seq actually advanced (zero flicker!)
  if (job.live_frame_url && job.frame_seq > 0) {
    const stage = document.getElementById("br-live-stage");
    let img = document.getElementById("br-live-img");
    if (!img && stage) {
      stage.innerHTML = `<img id="br-live-img" data-frame-seq="${job.frame_seq}" src="${escapeHtml(job.live_frame_url)}?seq=${job.frame_seq}&t=${Date.now()}" alt="Live Chromium Stream" class="browser-shot-img" />`;
    } else if (img && Number(img.dataset.frameSeq || 0) !== job.frame_seq) {
      img.dataset.frameSeq = String(job.frame_seq);
      img.src = `${job.live_frame_url}?seq=${job.frame_seq}&t=${Date.now()}`;
    }
  }

  // Update live Chrome Network Tab in place
  const reqs = job.network_requests || [];
  const pendingCount = reqs.filter((n) => n.state === "pending" || n.status == null).length;
  const errCount = reqs.filter((n) => n.state === "error" || (n.status || 0) >= 400).length;
  const appCount = reqs.filter((n) => n.resource_type === "document" || n.resource_type === "fetch" || n.resource_type === "xhr" || n.state === "error" || (n.status || 0) >= 400).length;
  const netDet = document.getElementById("br-net-details");
  if (netDet) {
    const sumSpan = netDet.querySelector("summary > span:first-child");
    const cntSpan = netDet.querySelector("summary > .tab-count");
    if (sumSpan) sumSpan.textContent = `Chrome-Netzwerktab (${reqs.length}${pendingCount > 0 ? ` · ${pendingCount} aktiv` : ""})`;
    if (cntSpan) cntSpan.textContent = `${errCount} Fehler`;
    const btnAll = netDet.querySelector('[data-br-net-filter="all"]');
    const btnApp = netDet.querySelector('[data-br-net-filter="app"]');
    const btnErr = netDet.querySelector('[data-br-net-filter="errors"]');
    if (btnAll) btnAll.textContent = `Alle ${reqs.length}`;
    if (btnApp) btnApp.textContent = `Doc / Fetch / XHR ${appCount}`;
    if (btnErr) btnErr.textContent = `Fehler ${errCount}`;
    const rowsEl = document.getElementById("br-net-rows");
    if (rowsEl) rowsEl.innerHTML = renderBrowserNetworkRowsHtml(reqs);
  }

  // Update live Console in place
  const logs = job.console_logs || [];
  const elCSum = document.getElementById("br-console-summary");
  const elCErr = document.getElementById("br-console-errs");
  const elCRows = document.getElementById("br-console-rows");
  if (elCSum) elCSum.textContent = `Browser-Konsole (${logs.length})`;
  if (elCErr) elCErr.textContent = `${logs.filter((c) => c.type === "error").length} Errors`;
  if (elCRows) elCRows.innerHTML = renderBrowserConsoleRowsHtml(logs);
}

function pollBrowserLiveJob(filePath, jobId) {
  if (browserLivePollHandles[filePath]) {
    clearTimeout(browserLivePollHandles[filePath]);
    delete browserLivePollHandles[filePath];
  }
  const tick = async () => {
    try {
      const res = await fetch(`/api/browser/run/status?id=${encodeURIComponent(jobId)}`);
      if (!res.ok) {
        delete browserLiveJobs[filePath];
        renderBrowserView();
        return;
      }
      const data = await res.json();
      if (data.live_auth) {
        liveAuthStatus = data.live_auth;
        updatePluginBadges();
      }
      const job = data.job;
      if (!job) return;
      if (job.running) {
        browserLiveJobs[filePath] = job;
        patchLiveBrowserViewInPlace(filePath, job);
        browserLivePollHandles[filePath] = setTimeout(tick, 250);
        return;
      }
      // Finished!
      delete browserLiveJobs[filePath];
      delete browserLivePollHandles[filePath];
      if (job.result) {
        browserRunResults[filePath] = job.result;
      } else {
        browserRunResults[filePath] = { ok: false, error: job.error || "Unbekannter Fehler" };
      }
      renderExplorer();
      if (activeBrowserTarget?.file_path === filePath) {
        renderBrowserView();
      }
    } catch (err) {
      delete browserLiveJobs[filePath];
      delete browserLivePollHandles[filePath];
      browserRunResults[filePath] = { ok: false, error: err?.message || String(err) };
      if (activeBrowserTarget?.file_path === filePath) {
        renderBrowserView();
      }
    }
  };
  browserLivePollHandles[filePath] = setTimeout(tick, 180);
}

function renderBrowserView() {
  if (!activeBrowserTarget || !engineState || !elBrowserViewBody) return;
  const target = activeBrowserTarget;
  const browserCfg = getBrowserEngineConfig();
  const defaultBase = browserCfg?.base_url || apiLiveBaseUrl || "http://localhost:3000";
  const configuredAccounts = (projectConfig?.accounts || engineState?.config?.accounts || []).filter((a) => a.enabled !== false);
  const isStoryTarget = target.kind === "story" && target.story;
  const storyRole = isStoryTarget && target.story.role ? String(target.story.role).toLowerCase() : null;
  const isAuthedPage = storyRole
    ? storyRole !== "guest" && storyRole !== "anon"
    : String(target.target_file || target.file_path || "").includes("(authed)") ||
      String(target.target_file || target.file_path || "").includes("(studio)") ||
      target.route.includes("/admin") ||
      target.route.includes("/dashboard") ||
      target.route.includes("/decks") ||
      target.route.includes("/goals") ||
      target.route.includes("/profile") ||
      target.route.includes("/practice");
  const roleMatchedAcc = storyRole
    ? configuredAccounts.find((a) => a.id === storyRole || a.role === storyRole)
    : null;
  const defaultAuthAcc =
    roleMatchedAcc ||
    configuredAccounts.find((a) => a.role === "admin") ||
    configuredAccounts.find((a) => a.auth !== "none") ||
    configuredAccounts[0];
  const draft = browserRunnerDrafts[target.file_path] || {
    baseUrl: defaultBase,
    routePattern: target.route,
    route: materializeBrowserRouteForUi(target.route),
    routeTouched: false,
    accountId: isAuthedPage ? (defaultAuthAcc?.id || "guest") : "guest",
    device: "desktop",
    headed: browserCfg?.mode === "headed",
  };
  if (!draft.routeTouched) {
    draft.route = materializeBrowserRouteForUi(target.route);
  }
  browserRunnerDrafts[target.file_path] = draft;

  const liveJob = browserLiveJobs[target.file_path] || null;
  let lastRes = browserRunResults[target.file_path] || null;
  if (!lastRes && engineState?.browser_report?.results?.length) {
    const suiteMatch = isStoryTarget
      ? engineState.browser_report.results.find((r) => r.scenario_id === `browser_story::${target.story.id}`)
      : engineState.browser_report.results.find((r) => r.observed?.route === target.file_path);
    if (suiteMatch) {
      const td = (suiteMatch.trace || []).find((t) => t.kind === "browser_run")?.data || {};
      lastRes = {
        ok: true,
        passed: Boolean(suiteMatch.passed),
        warning: Boolean(suiteMatch.passed && (td.warning || String(suiteMatch.outcome || "").includes("⚠"))),
        browser: td.browser || "Chromium (Suite-Lauf)",
        url: td.url || "",
        final_url: td.final_url || "",
        route: td.resolved_url || target.route,
        status: td.status || 200,
        duration_ms: suiteMatch.duration_ms || 0,
        checks: suiteMatch.checks || [],
        console_logs: td.console_logs || [],
        network_requests: td.network_requests || [],
        screenshot_url: td.screenshot_url || (td.screenshot_file ? `/api/browser-screenshot/${encodeURIComponent(td.screenshot_file)}` : null),
      };
    }
  }
  const authPluginId = projectConfig?.plugins?.auth?.plugin || liveAuthStatus?.active_auth_plugin || "better-auth";
  const accountStatusMap = new Map((liveAuthStatus?.accounts || []).map((a) => [a.id, a]));

  if (elBrowserViewBadges) {
    elBrowserViewBadges.innerHTML = [
      `<span class="micro-tag verified">Playwright Chromium</span>`,
      isStoryTarget ? `<span class="micro-tag verified">▶ E2E Story (${(target.story.steps || []).length} Steps)</span>` : "",
      storyRole ? `<span class="micro-tag">@as ${escapeHtml(storyRole)}</span>` : "",
      isAuthedPage ? `<span class="micro-tag">🔒 Auth-Route</span>` : `<span class="micro-tag">Public Page</span>`,
      !isStoryTarget ? (target.is_async_rsc ? `<span class="micro-tag rsc">RSC</span>` : `<span class="micro-tag">Client</span>`) : "",
    ].join("");
  }
  if (elBrowserViewRoute) elBrowserViewRoute.textContent = isStoryTarget ? target.title : target.route;
  if (elBrowserViewFile) elBrowserViewFile.textContent = isStoryTarget ? `${target.route} · ${target.target_file || ""}` : target.file_path;

  const accountOptionsHtml = configuredAccounts
    .map((acc) => {
      const st = accountStatusMap.get(acc.id);
      let suffix = "";
      if (acc.auth !== "none" && acc.role !== "guest") {
        if (st?.logged_in) suffix = ` (✓ ${st.session_email || "aktiv"})`;
        else if (st?.env_ready) suffix = ` (Auto-Login .env)`;
        else suffix = ` (⚠ .env fehlt)`;
      }
      return `<option value="${escapeHtml(acc.id)}" ${draft.accountId === acc.id ? "selected" : ""}>${escapeHtml(acc.label)}${escapeHtml(suffix)}</option>`;
    })
    .join("");

  const resultHtml = liveJob
    ? renderLiveBrowserViewHtml(liveJob)
    : lastRes
      ? lastRes.needs_login || !lastRes.ok
        ? `<div class="drift-alert-box ${lastRes.needs_login ? "" : "error"}"><strong>${lastRes.needs_login ? "Account nicht eingeloggt:" : "Chromium-Test fehlgeschlagen:"}</strong> ${escapeHtml(lastRes.error || "Unbekannter Fehler")}</div>`
        : `
          <div class="browser-result-grid">
            <div class="browser-shot-frame">
              <div class="browser-shot-bar">
                <span class="browser-shot-url" title="${escapeHtml(lastRes.final_url || lastRes.url)}">${escapeHtml(lastRes.final_url || lastRes.url)}</span>
                <span class="micro-tag">${escapeHtml(lastRes.browser || "Chromium")}</span>
                <span class="pill ${!lastRes.passed ? "pill-fail" : lastRes.warning ? "pill-warn" : "pill-pass"}">HTTP ${lastRes.status} · ${lastRes.duration_ms}ms</span>
              </div>
              ${
                lastRes.screenshot_url
                  ? `<a href="${escapeHtml(lastRes.screenshot_url)}" target="_blank" rel="noopener" title="Screenshot in voller Größe öffnen">
                      <img src="${escapeHtml(lastRes.screenshot_url)}?t=${Date.now()}" alt="Chromium Screenshot von ${escapeHtml(lastRes.route)}" class="browser-shot-img" />
                    </a>`
                  : `<div class="empty-hint">Kein Screenshot erzeugt.</div>`
              }
            </div>

            <div class="browser-details-col">
              <div class="api-card">
                <div class="api-card-head">
                  <span class="api-card-title">Browser-Checks (${(lastRes.checks || []).filter((c) => c.passed).length}/${(lastRes.checks || []).length})</span>
                  <span class="pill ${!lastRes.passed ? "pill-fail" : lastRes.warning ? "pill-warn" : "pill-pass"}">${!lastRes.passed ? "FAIL" : lastRes.warning ? "⚠ WARN" : "PASS"}</span>
                </div>
                <ul class="status-row-checks" style="border-top:none;padding-top:0;">
                  ${(lastRes.checks || []).map((c) => renderCheckItemHtml(c)).join("")}
                </ul>
              </div>

              ${renderBrowserNetworkPanelHtml(lastRes.network_requests || [], false)}

              <details class="api-check-exchange" ${(lastRes.console_logs || []).some((c) => c.type === "error") ? "open" : ""}>
                <summary>
                  <span>Browser-Konsole (${(lastRes.console_logs || []).length})</span>
                  <span class="tab-count">${(lastRes.console_logs || []).filter((c) => c.type === "error").length} Errors</span>
                </summary>
                <div class="browser-log-list">${renderBrowserConsoleRowsHtml(lastRes.console_logs || [])}</div>
              </details>
            </div>
          </div>
        `
      : `<div class="runner-empty-note">Startet eine echte <strong>Chromium</strong>-Instanz gegen <code>${escapeHtml(draft.baseUrl)}</code>, streamt <strong>Live-Vorschau &amp; Chrome-Netzwerktab</strong> in Echtzeit, wartet alle Netzwerk-Requests &amp; Lade-Skeletons ab und prüft Konsole, 5xx &amp; Layout-Overflow.</div>`;

  const browserOptionsList = availableBrowserEngines.length > 0
    ? availableBrowserEngines
    : [
        { id: "chromium", name: "Chromium", available: true },
        { id: "firefox", name: "Firefox", available: true },
        { id: "webkit", name: "WebKit (Safari)", available: true },
      ];
  const activeBrowserId = draft.browser || (getBrowserEngineConfig()?.browsers?.[0]) || "chromium";
  const browserOptionsHtml = browserOptionsList
    .map(
      (b) =>
        `<option value="${escapeHtml(b.id)}" ${activeBrowserId === b.id ? "selected" : ""}>${escapeHtml(b.name)}${b.available === false ? " (nicht installiert)" : ""}</option>`
    )
    .join("");
  const activeBrowserName = browserOptionsList.find((b) => b.id === activeBrowserId)?.name || "Chromium";

  elBrowserViewBody.innerHTML = `
    <section class="api-runner-surface" aria-label="Playwright E2E Browser-Runner">
      <div class="api-runner-head">
        <div>
          <span class="api-runner-title">Echter Multi-Browser-Runner (Playwright)</span>
          <span class="api-runner-sub">Chromium, Firefox &amp; WebKit (Safari) · Live-Vorschau, Netzwerktab, Session-Cookies &amp; Layout-Prüfung</span>
        </div>
      </div>
      <div class="api-tester-controls">
        <select id="br-browser" class="api-tester-select" title="Browser-Engine auswählen">
          ${browserOptionsHtml}
        </select>
        <select id="br-account" class="api-tester-select" title="Test-Account (Session-Cookie)">
          ${accountOptionsHtml}
        </select>
        <select id="br-device" class="api-tester-select" title="Viewport">
          <option value="desktop" ${draft.device !== "mobile" ? "selected" : ""}>Desktop (1280×800)</option>
          <option value="mobile" ${draft.device === "mobile" ? "selected" : ""}>Mobile (390×844)</option>
        </select>
        <select id="br-headed" class="api-tester-select" title="Browser-Fenster">
          <option value="headless" ${!draft.headed ? "selected" : ""}>Headless</option>
          <option value="headed" ${draft.headed ? "selected" : ""}>Sichtbar (Headed)</option>
        </select>
        <input id="br-baseurl" class="api-tester-input" style="flex:0 1 175px;" type="text" value="${escapeHtml(draft.baseUrl)}" placeholder="http://localhost:3000" />
        <input id="br-route" class="api-tester-input" type="text" value="${escapeHtml(draft.route)}" placeholder="/en/..." ${isStoryTarget ? "readonly" : ""} />
        <button id="btn-browser-run-one" type="button" class="btn btn-primary btn-small" ${liveJob ? "disabled" : ""}>${liveJob ? "● Streamt live…" : isStoryTarget ? `▶ Story in ${escapeHtml(activeBrowserName)}` : `▶ In ${escapeHtml(activeBrowserName)} testen`}</button>
      </div>
      ${
        isStoryTarget
          ? `<div class="ro-muted" style="font-family:var(--font-mono);font-size:11px;">Schritte: ${(target.story.steps || []).map((st, idx) => `${idx + 1}. ${escapeHtml(formatStoryStepLabel(st))}`).join(" → ")}${(target.story.cleanup || []).length > 0 ? `<br/>Auto-Cleanup (finally): ${(target.story.cleanup || []).map((cl, idx) => `${idx + 1}. ${escapeHtml(formatCleanupStepLabel(cl))}`).join(" → ")}` : ""}</div>`
          : ""
      }
      <div class="runner-auth-strip">
        <span class="runner-auth-label">Auth-Plugin</span>
        <span class="micro-tag verified">${escapeHtml(authPluginId)}</span>
        <span class="runner-auth-label">Browser</span>
        <span class="micro-tag">${draft.headed ? `Headed ${escapeHtml(activeBrowserName)}` : `Headless ${escapeHtml(activeBrowserName)}`}</span>
        <button type="button" class="link-btn" id="btn-br-manage-auth" style="margin-left:auto;">Auth &amp; Accounts verwalten →</button>
      </div>
      <div id="browser-run-output">${resultHtml}</div>
    </section>
  `;

  bindBrowserNetFilters(target.file_path);

  document.getElementById("btn-br-manage-auth")?.addEventListener("click", () => {
    switchGlobalView("settings", { settingsTab: "auth" });
  });

  const selBrowser = document.getElementById("br-browser");
  const selAcc = document.getElementById("br-account");
  const selDev = document.getElementById("br-device");
  const selHeaded = document.getElementById("br-headed");
  const inpBase = document.getElementById("br-baseurl");
  const inpRoute = document.getElementById("br-route");
  selBrowser?.addEventListener("change", () => { draft.browser = selBrowser.value; renderBrowserView(); });
  selAcc?.addEventListener("change", () => { draft.accountId = selAcc.value; });
  selDev?.addEventListener("change", () => { draft.device = selDev.value; });
  selHeaded?.addEventListener("change", () => { draft.headed = selHeaded.value === "headed"; });
  inpBase?.addEventListener("input", () => { draft.baseUrl = inpBase.value; });
  inpRoute?.addEventListener("input", () => { draft.route = inpRoute.value; draft.routeTouched = true; });

  const btnRun = document.getElementById("btn-browser-run-one");
  btnRun?.addEventListener("click", async () => {
    btnRun.disabled = true;
    btnRun.textContent = `● Starte ${activeBrowserName}…`;
    try {
      const res = await fetch("/api/browser/run/start", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          browser: selBrowser?.value || activeBrowserId,
          base_url: inpBase?.value || draft.baseUrl,
          route: inpRoute?.value || draft.route,
          target_key: target.file_path,
          story_id: isStoryTarget ? target.story.id : undefined,
          account_id: selAcc?.value || draft.accountId,
          device: selDev?.value || draft.device,
          headed: (selHeaded?.value || (draft.headed ? "headed" : "headless")) === "headed",
        }),
      });
      const data = await res.json();
      if (data.live_auth) {
        liveAuthStatus = data.live_auth;
        updatePluginBadges();
      }
      if (!data.ok || data.needs_login || !data.job_id) {
        browserRunResults[target.file_path] = data;
        renderBrowserView();
        return;
      }
      browserLiveJobs[target.file_path] = data.job;
      renderBrowserView();
      pollBrowserLiveJob(target.file_path, data.job_id);
    } catch (err) {
      browserRunResults[target.file_path] = { ok: false, error: err?.message || String(err) };
      renderBrowserView();
    }
  });
}

function renderWatchButton() {
  if (!btnWatchToggle) return;
  const enabled = Boolean(watchStatus?.enabled);
  const rtId = watchStatus?.runtime_id || engineState?.spec?.runtime?.id || "";
  const shortRt = rtId === "nextjs-app-router" ? "Next.js" : rtId ? rtId.split("-")[0] : "";
  btnWatchToggle.classList.toggle("active", enabled);
  btnWatchToggle.setAttribute("aria-pressed", String(enabled));
  if (elWatchBtnLabel) {
    elWatchBtnLabel.textContent = enabled
      ? `Watch${shortRt ? ` · ${shortRt}` : ""}`
      : "Watch";
  }
  const files = watchStatus?.watched_files || 0;
  const triggers = watchStatus?.trigger_count || 0;
  btnWatchToggle.title = enabled
    ? `Watch-Mode aktiv (${watchStatus?.runtime_name || "Runtime"} · ${files} Dateien überwacht · ${triggers} Trigger) — Klicken zum Pausieren`
    : `Runtime-abhängigen Watch-Mode aktivieren (${watchStatus?.runtime_name || engineState?.spec?.runtime?.name || "Auto"})`;
}

function stopWatchPolling() {
  if (watchPollHandle) {
    clearTimeout(watchPollHandle);
    watchPollHandle = null;
  }
}

function scheduleWatchPoll() {
  stopWatchPolling();
  if (!watchStatus?.enabled) return;
  watchPollHandle = setTimeout(async () => {
    await fetchWatchStatus(true);
    scheduleWatchPoll();
  }, 1800);
}

async function fetchWatchStatus(fromPoll = false) {
  try {
    const res = await fetch("/api/watch/status");
    if (!res.ok) return;
    const data = await res.json();
    const prevTriggers = lastSeenWatchTriggers;
    watchStatus = data;
    if (!fromPoll) {
      lastSeenWatchTriggers = data.trigger_count || 0;
    } else if ((data.trigger_count || 0) > prevTriggers) {
      lastSeenWatchTriggers = data.trigger_count || 0;
      const latest = (data.events || [])[0];
      if (latest) {
        const engLbl =
          latest.engine_filter === "http-api"
            ? "HTTP / API"
            : latest.engine_filter === "ve-core"
              ? "Auon Core"
              : "Alle Engines";
        showStageBanner(
          `<span><strong>● Watch (${escapeHtml(data.runtime_name || "Runtime")}):</strong> <code>${escapeHtml(latest.file)}</code> geändert → <strong>${escapeHtml(engLbl)}</strong> wird automatisch neu geprüft (${escapeHtml(latest.rule)}).</span>`
        );
      }
      if (!verificationRunning) {
        pollVerificationStatus(false);
      }
      if (settingsViewOpen && activeSettingsTab === "runtime") {
        renderSettingsConfigPanels();
      }
    }
    renderWatchButton();
    if (data.enabled && !watchPollHandle) {
      scheduleWatchPoll();
    } else if (!data.enabled) {
      stopWatchPolling();
    }
  } catch {}
}

async function toggleWatchMode(explicitEnabled = null) {
  if (btnWatchToggle) btnWatchToggle.disabled = true;
  try {
    const body = explicitEnabled === null ? {} : { enabled: Boolean(explicitEnabled) };
    const res = await fetch("/api/watch/toggle", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    if (!res.ok) return;
    const data = await res.json();
    watchStatus = data;
    lastSeenWatchTriggers = data.trigger_count || 0;
    renderWatchButton();
    if (data.enabled) {
      scheduleWatchPoll();
      showStageBanner(
        `<span><strong>● Watch-Mode aktiv (${escapeHtml(data.runtime_name || "Runtime")}):</strong> Überwacht <strong>${data.watched_files || 0}</strong> Dateien in <code>${escapeHtml((data.watch_paths || []).join(", "))}</code>.</span>`
      );
    } else {
      stopWatchPolling();
      showStageBanner(`<span><strong>○ Watch-Mode pausiert.</strong> Automatische Re-Verifikation bei Dateiänderungen ist aus.</span>`);
    }
    if (settingsViewOpen && activeSettingsTab === "runtime") {
      renderSettingsConfigPanels();
    }
  } finally {
    if (btnWatchToggle) btnWatchToggle.disabled = false;
  }
}

function formatWatchTime(ms) {
  if (!ms) return "—";
  try {
    return new Date(ms).toLocaleTimeString("de-DE", { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  } catch {
    return "—";
  }
}

function covTier(pct) {
  if (pct >= 80) return "good";
  if (pct >= 45) return "mid";
  return "low";
}

function openCoverageGapAction(gap) {
  if (!gap?.action_kind || !gap?.action_target) return;
  if (gap.action_kind === "browser_page") {
    const pages = engineState?.spec?.pages || [];
    const match = pages.find((p) => p.file_path === gap.action_target || p.route === gap.action_target);
    if (match) openBrowserView(match);
    return;
  }
  if (gap.action_kind === "api") {
    const apis = engineState?.spec?.api_routes || [];
    const match = apis.find((a) => a.file_path === gap.action_target || a.route === gap.action_target);
    if (match) openApiView(match);
    return;
  }
  if (gap.action_kind === "component") {
    const [compName, compPath] = String(gap.action_target).split("::");
    if (compName) selectComponentEntry(compName, compPath || "");
  }
}

function isWarningCheckItem(c) {
  if (!c || !c.passed) return false;
  const lbl = String(c.label || "");
  return Boolean(
    c.warning ||
      lbl.startsWith("⚠") ||
      lbl.startsWith("Runtime-Warnung") ||
      lbl.startsWith("Keine Test-Entität")
  );
}

async function fetchHistoryOverview() {
  try {
    const res = await fetch("/api/history");
    if (!res.ok) return;
    const data = await res.json();
    historyOverview = data;
    // Hydrate persisted single runs into browserRunResults (without overwriting newer in-memory runs)
    if (data.single_runs && typeof data.single_runs === "object") {
      for (const [k, v] of Object.entries(data.single_runs)) {
        if (!k.startsWith("api::") && !browserRunResults[k]) {
          browserRunResults[k] = v;
        }
      }
    }
    if (elStCountHistory) {
      elStCountHistory.textContent = String(data.total_runs || (data.runs || []).length || 0);
    }
  } catch {}
}

async function loadHistoricalRunIntoView(runId) {
  try {
    const res = await fetch(`/api/history/${runId}`);
    if (!res.ok) return;
    const detail = await res.json();
    if (!engineState || !detail?.summary) return;
    if (!viewingHistoricalRun) {
      viewingHistoricalRun = {
        id: detail.summary.id,
        created_at_ms: detail.summary.created_at_ms,
        prevState: {
          logic_report: engineState.logic_report,
          api_report: engineState.api_report,
          story_report: engineState.story_report,
          driver_report: engineState.driver_report,
          browser_report: engineState.browser_report,
          coverage: engineState.coverage,
        },
      };
    } else {
      viewingHistoricalRun.id = detail.summary.id;
      viewingHistoricalRun.created_at_ms = detail.summary.created_at_ms;
    }
    engineState.logic_report = detail.logic_report;
    engineState.api_report = detail.api_report;
    engineState.story_report = detail.story_report;
    engineState.driver_report = detail.driver_report;
    engineState.browser_report = detail.browser_report;
    if (detail.coverage) engineState.coverage = detail.coverage;
    lastVerifyElapsedSec = (detail.summary.duration_ms || 0) / 1000;
    renderHeaderAndDiagnostics();
    renderExplorer();
    renderStatusView();
  } catch {}
}

function exitHistoricalRunView() {
  if (!viewingHistoricalRun || !engineState) return;
  const p = viewingHistoricalRun.prevState;
  engineState.logic_report = p.logic_report;
  engineState.api_report = p.api_report;
  engineState.story_report = p.story_report;
  engineState.driver_report = p.driver_report;
  engineState.browser_report = p.browser_report;
  engineState.coverage = p.coverage;
  viewingHistoricalRun = null;
  renderHeaderAndDiagnostics();
  renderExplorer();
  renderStatusView();
}

function formatHistoryDateTime(ms) {
  if (!ms) return "—";
  try {
    return new Date(ms).toLocaleString("de-DE", {
      day: "2-digit",
      month: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return "—";
  }
}

function updatePluginBadges() {
  const httpEng = getHttpEngineConfig();
  if (elExplorerApiModePill) {
    const isLive = httpEng?.mode === "live_http";
    elExplorerApiModePill.textContent = isLive ? `Live HTTP (${httpEng?.base_url || apiLiveBaseUrl})` : "In-Process";
  }
  const brEng = getBrowserEngineConfig();
  if (elExplorerBrowserModePill) {
    const modeLbl = brEng?.mode === "headed" ? "Headed" : "Headless";
    const scopeLbl = brEng?.scope === "smoke" ? "Smoke (10)" : "Alle Pages";
    elExplorerBrowserModePill.textContent = `${modeLbl} · ${scopeLbl}`;
  }
  const allEngines = projectConfig?.plugins?.engines || engineState?.config?.plugins?.engines || [];
  if (elSettingsEnginesCount) elSettingsEnginesCount.textContent = String(allEngines.length);
  const allAccounts = (projectConfig?.accounts || engineState?.config?.accounts || []);
  if (elSettingsAuthCount) elSettingsAuthCount.textContent = String(allAccounts.length);
  if (elSettingsRuntimeBadge) {
    const rt = engineState?.spec?.runtime;
    if (rt) {
      const shortName = rt.id === "nextjs-app-router" ? "Next.js" : rt.name.split(" ")[0];
      const major = rt.version ? ` ${rt.version.split(".")[0]}` : "";
      elSettingsRuntimeBadge.textContent = `${shortName}${major}`;
    } else {
      elSettingsRuntimeBadge.textContent = "Auto";
    }
  }

  const accs = (liveAuthStatus?.accounts || []).filter((a) => a.enabled !== false && a.auth !== "none");
  const missingCount = accs.filter((a) => !a.env_ready && !a.logged_in).length;
  const envOv = countEnvOverrides();
  const attention = missingCount + envOv;
  if (elSettingsAttentionBadge) {
    if (attention > 0) {
      elSettingsAttentionBadge.textContent = String(attention);
      elSettingsAttentionBadge.classList.remove("hidden");
    } else {
      elSettingsAttentionBadge.classList.add("hidden");
    }
  }
}

function openPluginsView(tab = "engines") {
  switchGlobalView("settings", { settingsTab: tab });
}

function closePluginsView() {
  if (activeGlobalView === "settings") {
    switchGlobalView("workbench");
  }
}

function renderSettingsConfigPanels() {
  if (!settingsViewOpen || !projectConfig) return;
  if (!projectConfig.plugins) projectConfig.plugins = {};
  if (!projectConfig.plugins.runtime) projectConfig.plugins.runtime = { adapter: "auto", modules: {} };
  const runtimeCfg = projectConfig.plugins.runtime;
  const detectedRuntime = engineState?.spec?.runtime || null;
  const engines = projectConfig.plugins?.engines || [];

  // ---- TAB 0: Runtime & Framework ----
  if (elSettingsRuntimeBody) {
    const rtModules = detectedRuntime?.modules || [];
    const signalsHtml = (detectedRuntime?.signals || [])
      .map((s) => `<span class="micro-tag">${escapeHtml(s)}</span>`)
      .join("");
    const modulesHtml = rtModules
      .map((m) => {
        const isOn =
          runtimeCfg.modules && Object.prototype.hasOwnProperty.call(runtimeCfg.modules, m.id)
            ? Boolean(runtimeCfg.modules[m.id])
            : m.enabled !== false;
        return `
          <div class="runtime-module-row ${isOn ? "active" : ""}">
            <div class="runtime-module-main">
              <label class="compact-check inline">
                <input type="checkbox" data-rt-module="${escapeHtml(m.id)}" ${isOn ? "checked" : ""} />
                <strong>${escapeHtml(m.name)}</strong>
              </label>
              <span class="mono-muted">${escapeHtml(m.description)}</span>
            </div>
            <div class="runtime-module-meta">
              ${m.stats ? `<span class="micro-tag ${isOn ? "verified" : ""}">${escapeHtml(m.stats)}</span>` : ""}
              <span class="micro-tag">${escapeHtml(m.id)}</span>
            </div>
          </div>
        `;
      })
      .join("");

    elSettingsRuntimeBody.innerHTML = `
      <div class="settings-section-head">
        <div>
          <h3>Runtime &amp; Framework</h3>
          <p class="settings-section-sub">Erkennt automatisch die Projekt-Runtime und lädt modulare Analyse- &amp; Sandbox-Module für dieses Framework.</p>
        </div>
        ${
          detectedRuntime
            ? `<span class="pill pill-pass">${escapeHtml(detectedRuntime.name)}${detectedRuntime.version ? ` · v${escapeHtml(detectedRuntime.version)}` : ""}</span>`
            : `<span class="pill pill-neutral">Wird erkannt…</span>`
        }
      </div>
      ${pluginsSaveMsg ? `<div class="drift-alert-box clean">${escapeHtml(pluginsSaveMsg)}</div>` : ""}

      <div class="api-card">
        <div class="api-card-head">
          <span class="api-card-title">Erkannte Runtime &amp; Adapter</span>
          <span class="micro-tag">Modular · auon.config.json</span>
        </div>
        <div class="plugin-field-row">
          <div class="plugin-field">
            <label>Runtime-Adapter</label>
            <select id="cfg-runtime-adapter" class="api-tester-select">
              <option value="auto" ${(!runtimeCfg.adapter || runtimeCfg.adapter === "auto") ? "selected" : ""}>Automatisch erkennen (empfohlen)</option>
              <option value="nextjs-app-router" ${runtimeCfg.adapter === "nextjs-app-router" ? "selected" : ""}>Next.js (App Router)</option>
              <option value="python-fastapi-django" ${runtimeCfg.adapter === "python-fastapi-django" ? "selected" : ""}>Python (FastAPI / Django)</option>
              <option value="php-laravel" ${runtimeCfg.adapter === "php-laravel" ? "selected" : ""}>PHP (Laravel)</option>
              <option value="generic-ts" ${runtimeCfg.adapter === "generic-ts" ? "selected" : ""}>TypeScript / React (Generisch)</option>
            </select>
          </div>
          <div class="plugin-field" style="grid-column: span 2;">
            <label>Erkannte Projekt-Signale</label>
            <div class="runtime-signals-row">${signalsHtml || `<span class="mono-muted">Keine Signale</span>`}</div>
          </div>
        </div>
      </div>

      <div class="api-card">
        <div class="api-card-head">
          <span class="api-card-title">Geladene Runtime-Module (${rtModules.length})</span>
          <span class="mono-muted">Änderungen werden beim Speichern sofort neu analysiert</span>
        </div>
        <div class="runtime-module-list">
          ${modulesHtml || `<div class="empty-hint">Keine Runtime-Module für diesen Adapter.</div>`}
        </div>
      </div>

      ${(() => {
        const warnRules = detectedRuntime?.warning_rules || [];
        const rulesHtml = warnRules
          .map((r) => {
            const modOff =
              r.module_id &&
              runtimeCfg.modules &&
              Object.prototype.hasOwnProperty.call(runtimeCfg.modules, r.module_id) &&
              runtimeCfg.modules[r.module_id] === false;
            const hasRuleOverride =
              runtimeCfg.modules && Object.prototype.hasOwnProperty.call(runtimeCfg.modules, r.id);
            const isOn = hasRuleOverride ? Boolean(runtimeCfg.modules[r.id]) : !modOff && r.enabled !== false;
            const patsHtml = (r.match_all || [])
              .map((p) => `<span class="micro-tag">${escapeHtml(p)}</span>`)
              .join("");
            return `
              <div class="runtime-module-row ${isOn ? "active" : ""}">
                <div class="runtime-module-main">
                  <label class="compact-check inline">
                    <input type="checkbox" data-rt-warn-rule="${escapeHtml(r.id)}" ${isOn ? "checked" : ""} />
                    <strong>⚠ ${escapeHtml(r.label)}</strong>
                  </label>
                  <span class="mono-muted">${escapeHtml(r.reason)}</span>
                  <div class="watch-tags-wrap" style="margin-top:4px;">
                    <span class="micro-tag">Quelle: ${escapeHtml(r.source || "any")}</span>
                    ${patsHtml}
                    ${r.reference ? `<span class="micro-tag verified">${escapeHtml(r.reference)}</span>` : ""}
                  </div>
                </div>
                <div class="runtime-module-meta">
                  <span class="micro-tag ${isOn ? "verified" : ""}">${isOn ? "Als ⚠ WARN aktiv" : "Als Fehler (aus)"}</span>
                  <span class="micro-tag">${escapeHtml(r.id)}</span>
                </div>
              </div>
            `;
          })
          .join("");

        return `
          <div class="api-card">
            <div class="api-card-head">
              <span class="api-card-title">Runtime-Warnregeln (${warnRules.length})</span>
              <span class="mono-muted">Nur für „${escapeHtml(detectedRuntime?.name || "diese Runtime")}“ registriert · andere Runtimes werten diese weiter als Fehler</span>
            </div>
            <div class="runtime-module-list">
              ${rulesHtml || `<div class="empty-hint">Diese Runtime registriert keine speziellen Framework-Warnregeln — alle Browser-Fehler bleiben harte Fehler.</div>`}
            </div>
          </div>
        `;
      })()}

      ${(() => {
        const w = watchStatus || {
          enabled: false,
          runtime_name: detectedRuntime?.name || "Runtime",
          watch_paths: detectedRuntime?.watch?.watch_paths || [],
          ignore_patterns: detectedRuntime?.watch?.ignore_patterns || [],
          extensions: detectedRuntime?.watch?.extensions || [],
          strategy_description: detectedRuntime?.watch?.strategy_description || "",
          watched_files: 0,
          trigger_count: 0,
          events: [],
        };
        const eventsHtml = (w.events || []).length
          ? `<div class="watch-event-list">${w.events
              .slice(0, 12)
              .map(
                (ev) => `
                  <div class="watch-event-row">
                    <div class="watch-event-main">
                      <span class="watch-event-file" title="${escapeHtml(ev.file)}">${escapeHtml(ev.file)}</span>
                      <span class="watch-event-reason">${escapeHtml(ev.reason)}</span>
                    </div>
                    <div class="watch-event-meta">
                      <span class="micro-tag">${escapeHtml(ev.rule)}</span>
                      <span class="micro-tag verified">→ ${escapeHtml(ev.engine_filter)}</span>
                      <span class="mono-muted">${escapeHtml(formatWatchTime(ev.at_ms))}</span>
                    </div>
                  </div>
                `
              )
              .join("")}</div>`
          : `<div class="empty-hint" style="padding:10px 6px;">${
              w.enabled
                ? "Watch-Mode aktiv — warte auf Dateiänderungen im Projekt…"
                : "Watch-Mode ist aktuell pausiert. Aktiviere ihn oben rechts oder hier, um Änderungen automatisch runtime-spezifisch neu zu prüfen."
            }</div>`;

        return `
          <div class="api-card">
            <div class="api-card-head">
              <div>
                <span class="api-card-title">Runtime-abhängiger Watch-Mode</span>
                <span class="mono-muted" style="margin-left:8px;">${w.enabled ? `● Aktiv · ${w.watched_files || 0} Dateien · ${w.trigger_count || 0} Trigger` : "○ Pausiert"}</span>
              </div>
              <button type="button" id="btn-settings-watch-toggle" class="btn btn-small ${w.enabled ? "btn-watch active" : "btn-primary"}">
                ${w.enabled ? "○ Watch pausieren" : "● Watch aktivieren"}
              </button>
            </div>
            <p class="plugin-card-desc">${escapeHtml(w.strategy_description || "Überwacht Projektdateien entsprechend der erkannten Runtime und startet nur betroffene Engines neu.")}</p>
            <div class="watch-meta-grid">
              <div class="watch-meta-box">
                <span class="watch-meta-label">Überwachte Pfade</span>
                <div class="watch-tags-wrap">${(w.watch_paths || []).map((p) => `<span class="micro-tag verified">${escapeHtml(p)}</span>`).join("") || `<span class="mono-muted">—</span>`}</div>
              </div>
              <div class="watch-meta-box">
                <span class="watch-meta-label">Ignoriert (Runtime)</span>
                <div class="watch-tags-wrap">${(w.ignore_patterns || []).map((p) => `<span class="micro-tag">${escapeHtml(p)}</span>`).join("") || `<span class="mono-muted">—</span>`}</div>
              </div>
              <div class="watch-meta-box">
                <span class="watch-meta-label">Dateiendungen</span>
                <div class="watch-tags-wrap">${(w.extensions || []).map((p) => `<span class="micro-tag">${escapeHtml(p)}</span>`).join("") || `<span class="mono-muted">—</span>`}</div>
              </div>
            </div>
            ${eventsHtml}
          </div>
        `;
      })()}
    `;

    document.getElementById("btn-settings-watch-toggle")?.addEventListener("click", () => {
      toggleWatchMode();
    });
    document.getElementById("cfg-runtime-adapter")?.addEventListener("change", (e) => {
      projectConfig.plugins.runtime.adapter = e.target.value;
    });
    for (const cb of elSettingsRuntimeBody.querySelectorAll("[data-rt-module]")) {
      cb.addEventListener("change", () => {
        if (!projectConfig.plugins.runtime.modules) projectConfig.plugins.runtime.modules = {};
        projectConfig.plugins.runtime.modules[cb.dataset.rtModule] = cb.checked;
        renderSettingsConfigPanels();
      });
    }
    for (const cb of elSettingsRuntimeBody.querySelectorAll("[data-rt-warn-rule]")) {
      cb.addEventListener("change", () => {
        if (!projectConfig.plugins.runtime.modules) projectConfig.plugins.runtime.modules = {};
        projectConfig.plugins.runtime.modules[cb.dataset.rtWarnRule] = cb.checked;
        renderSettingsConfigPanels();
      });
    }
  }
  const authCfg = projectConfig.plugins?.auth || {
    plugin: "better-auth",
    enabled: true,
    base_url: "http://localhost:3000",
    sign_in_path: "/api/auth/sign-in/email",
    session_path: "/api/auth/get-session",
    sign_out_path: "/api/auth/sign-out",
  };
  const accounts = projectConfig.accounts || [];
  const authPlugins = liveAuthStatus?.auth_plugins || [
    { id: "better-auth", name: "Better Auth", description: "E-Mail/Passwort-Login mit Session-Cookies" },
    { id: "bearer-token", name: "Bearer Token / API-Key", description: "Authorization: Bearer <token>" },
    { id: "custom-cookie", name: "Custom Cookie / Header", description: "Generisches Cookie-Auth-Plugin" },
  ];
  const envStatusById = new Map((liveAuthStatus?.accounts || []).map((a) => [a.id, a]));

  // ---- TAB 1: Engines, Browser-Matrix & Storage/KI-Logs ----
  if (elSettingsEnginesBody) {
    if (!projectConfig.storage) {
      projectConfig.storage = { dir: ".auon", auto_gitignore: true, logs_enabled: true, logs_dir: null };
    }
    const storageCfg = projectConfig.storage;
    const browserAdaptersList =
      availableBrowserEngines.length > 0
        ? availableBrowserEngines
        : [
            { id: "chromium", name: "Chromium", engine: "Blink / V8", available: true, install_hint: "npx playwright install chromium" },
            { id: "firefox", name: "Firefox", engine: "Gecko", available: false, install_hint: "npx playwright install firefox" },
            { id: "webkit", name: "WebKit (Safari)", engine: "WebKit", available: false, install_hint: "npx playwright install webkit" },
          ];

    const engineCardsHtml = engines
      .map((eng, idx) => {
        const isApi = eng.kind === "http-api" || eng.id === "http-api";
        const isBrowser = eng.kind === "browser";
        const dotCls = isApi ? "api" : isBrowser ? "browser" : "core";
        const runEngineTarget = isApi ? "http-api" : isBrowser ? "browser" : "auon-core";
        const runLabel = isApi
          ? "▶ Nur HTTP / API prüfen"
          : isBrowser
            ? "▶ Nur Browser-Suite prüfen"
            : "▶ Nur Auon Core prüfen";
        const selectedBrowsers = Array.isArray(eng.browsers) && eng.browsers.length > 0 ? eng.browsers : ["chromium"];
        const browserMatrixHtml = isBrowser
          ? `<div class="plugin-field" style="margin-top:4px;">
              <label>Aktive Browser-Adapter (Multi-Browser-Matrix)</label>
              <div style="display:flex;flex-wrap:wrap;gap:8px;margin-top:4px;">
                ${browserAdaptersList
                  .map((b) => {
                    const checked = selectedBrowsers.includes(b.id);
                    return `
                      <label class="compact-check inline" title="${escapeHtml(b.available ? `${b.name} (${b.engine}) bereit` : `Installieren: ${b.install_hint}`)}">
                        <input type="checkbox" data-eng-browser-idx="${idx}" data-eng-browser-id="${escapeHtml(b.id)}" ${checked ? "checked" : ""} />
                        <span>${escapeHtml(b.name)}</span>
                        <span class="micro-tag ${b.available ? "verified" : ""}">${b.available ? "✓ bereit" : "○ fehlt"}</span>
                      </label>
                    `;
                  })
                  .join("")}
              </div>
            </div>`
          : "";
        return `
          <div class="plugin-card ${eng.enabled ? "active" : ""}">
            <div class="plugin-card-top">
              <div style="display:flex;align-items:center;gap:8px;">
                <span class="engine-dot ${dotCls}" aria-hidden="true"></span>
                <span class="plugin-card-title">${escapeHtml(eng.name)}</span>
              </div>
              <label class="compact-check inline">
                <input type="checkbox" data-eng-toggle="${idx}" ${eng.enabled ? "checked" : ""} />
                <span>${eng.enabled ? "Aktiv" : "Deaktiviert"}</span>
              </label>
            </div>
            <p class="plugin-card-desc">${escapeHtml(eng.description || "")}</p>
            ${
              isApi
                ? `<div class="plugin-field-row">
                    <div class="plugin-field">
                      <label>Transport-Modus</label>
                      <select class="api-tester-select" data-eng-mode="${idx}">
                        <option value="in_process" ${eng.mode !== "live_http" ? "selected" : ""}>In-Process (route.ts ohne Server/DB)</option>
                        <option value="live_http" ${eng.mode === "live_http" ? "selected" : ""}>Live HTTP (echte curl/fetch Requests)</option>
                      </select>
                    </div>
                    <div class="plugin-field">
                      <label>Backend Base-URL</label>
                      <input class="api-tester-input" type="text" data-eng-baseurl="${idx}" value="${escapeHtml(eng.base_url || "http://localhost:3000")}" />
                    </div>
                  </div>`
                : isBrowser
                  ? `<div class="plugin-field-row">
                      <div class="plugin-field">
                        <label>Browser-Modus</label>
                        <select class="api-tester-select" data-eng-mode="${idx}">
                          <option value="headless" ${eng.mode !== "headed" ? "selected" : ""}>Headless (schnell)</option>
                          <option value="headed" ${eng.mode === "headed" ? "selected" : ""}>Sichtbar (Headed)</option>
                        </select>
                      </div>
                      <div class="plugin-field">
                        <label>App Base-URL</label>
                        <input class="api-tester-input" type="text" data-eng-baseurl="${idx}" value="${escapeHtml(eng.base_url || "http://localhost:3000")}" />
                      </div>
                    </div>
                    <div class="plugin-field-row">
                      <div class="plugin-field">
                        <label>Test-Umfang (Scope)</label>
                        <select class="api-tester-select" data-eng-scope="${idx}">
                          <option value="all_pages" ${eng.scope !== "smoke" ? "selected" : ""}>Alle Pages (vollständig)</option>
                          <option value="smoke" ${eng.scope === "smoke" ? "selected" : ""}>Kern-Routen (10 Smoke-Tests)</option>
                        </select>
                      </div>
                      <div class="plugin-field">
                        <label>Parallele Tabs</label>
                        <select class="api-tester-select" data-eng-concurrency="${idx}">
                          ${[1, 2, 3, 4, 6]
                            .map((n) => `<option value="${n}" ${(Number(eng.concurrency || 4) === n) ? "selected" : ""}>${n} ${n === 1 ? "Tab" : "Tabs"}${n === 4 ? " (Standard)" : ""}</option>`)
                            .join("")}
                        </select>
                      </div>
                    </div>
                    ${browserMatrixHtml}
                    <label class="compact-check inline" style="margin-top:4px;">
                      <input type="checkbox" data-eng-stories="${idx}" ${eng.include_stories !== false ? "checked" : ""} />
                      <span>E2E-User-Stories (@story + @cleanup) mitausführen</span>
                    </label>`
                  : `<div class="mono-muted">Führt OXC Static UI, Model-Checker, @case Logik &amp; @ui.action Verträge deterministisch aus.</div>`
            }
            <div style="display:flex;justify-content:flex-end;margin-top:auto;padding-top:4px;">
              <button type="button" class="btn btn-small" data-run-engine="${escapeHtml(runEngineTarget)}">${runLabel}</button>
            </div>
          </div>
        `;
      })
      .join("");

    const logsStatusNote = latestAgentLogs?.failures_md_path
      ? `<span class="micro-tag verified">Aktiver Log-Pfad: ${escapeHtml(latestAgentLogs.logs_dir || ".auon/logs")}</span>`
      : `<span class="micro-tag">Standard: ${escapeHtml(`${storageCfg.dir || ".auon"}/logs`)}</span>`;

    elSettingsEnginesBody.innerHTML = `
      <div class="settings-section-head">
        <div>
          <h3>Engine-Plugins &amp; Browser-Matrix</h3>
          <p class="settings-section-sub">Alle Run-Tools (<code>Auon Core</code>, <code>HTTP/API</code>, <code>Playwright Multi-Browser</code>) sind modular über <code>EngineRegistry</code> angebunden.</p>
        </div>
        <span class="micro-tag">auon.config.json</span>
      </div>
      ${pluginsSaveMsg ? `<div class="drift-alert-box clean">${escapeHtml(pluginsSaveMsg)}</div>` : ""}
      <div class="plugin-grid">${engineCardsHtml}</div>

      <div class="api-card" style="margin-top:14px;">
        <div class="api-card-head">
          <span class="api-card-title">Speicher &amp; KI-Logs (<code>storage</code>)</span>
          ${logsStatusNote}
        </div>
        <p class="plugin-card-desc">Schreibt nach jedem Lauf kompakte, maschinenlesbare Dateien (<code>failures.md</code>, <code>last-run.json</code>, <code>events.jsonl</code>) für KI-Agents — standardmäßig im git-ignorierten <code>.auon/</code>-Ordner, frei umstellbar.</p>
        <div class="plugin-field-row">
          <div class="plugin-field">
            <label>Basis-Verzeichnis (SQLite + Logs)</label>
            <input id="cfg-storage-dir" class="api-tester-input" type="text" value="${escapeHtml(storageCfg.dir || ".auon")}" placeholder=".auon" />
          </div>
          <div class="plugin-field">
            <label>Eigener Log-Pfad (optional, leer = &lt;dir&gt;/logs)</label>
            <input id="cfg-storage-logs-dir" class="api-tester-input" type="text" value="${escapeHtml(storageCfg.logs_dir || "")}" placeholder="z. B. .auon/logs oder tmp/auon-logs" />
          </div>
        </div>
        <div style="display:flex;gap:16px;flex-wrap:wrap;margin-top:8px;">
          <label class="compact-check inline">
            <input id="cfg-storage-logs-enabled" type="checkbox" ${storageCfg.logs_enabled !== false ? "checked" : ""} />
            <span>KI-Logs automatisch schreiben (<code>failures.md</code> &amp; <code>last-run.json</code>)</span>
          </label>
          <label class="compact-check inline">
            <input id="cfg-storage-gitignore" type="checkbox" ${storageCfg.auto_gitignore !== false ? "checked" : ""} />
            <span>Automatisch <code>.gitignore</code> (<code>*</code>) im Basis-Verzeichnis anlegen</span>
          </label>
        </div>
      </div>
    `;

    for (const el of elSettingsEnginesBody.querySelectorAll("[data-eng-toggle]")) {
      el.addEventListener("change", () => {
        engines[Number(el.dataset.engToggle)].enabled = el.checked;
        renderSettingsConfigPanels();
      });
    }
    for (const el of elSettingsEnginesBody.querySelectorAll("[data-eng-mode]")) {
      el.addEventListener("change", () => {
        engines[Number(el.dataset.engMode)].mode = el.value;
        updatePluginBadges();
      });
    }
    for (const el of elSettingsEnginesBody.querySelectorAll("[data-eng-baseurl]")) {
      el.addEventListener("input", () => {
        engines[Number(el.dataset.engBaseurl)].base_url = el.value;
        apiLiveBaseUrl = el.value;
      });
    }
    for (const el of elSettingsEnginesBody.querySelectorAll("[data-eng-browser-id]")) {
      el.addEventListener("change", () => {
        const idx = Number(el.dataset.engBrowserIdx);
        const bid = el.dataset.engBrowserId;
        const cur = new Set(Array.isArray(engines[idx].browsers) && engines[idx].browsers.length > 0 ? engines[idx].browsers : ["chromium"]);
        if (el.checked) {
          cur.add(bid);
        } else if (cur.size > 1) {
          cur.delete(bid);
        } else {
          el.checked = true; // Keep at least 1 browser selected
        }
        engines[idx].browsers = [...cur];
      });
    }
    document.getElementById("cfg-storage-dir")?.addEventListener("input", (e) => {
      projectConfig.storage.dir = e.target.value.trim() || ".auon";
    });
    document.getElementById("cfg-storage-logs-dir")?.addEventListener("input", (e) => {
      const v = e.target.value.trim();
      projectConfig.storage.logs_dir = v ? v : null;
    });
    document.getElementById("cfg-storage-logs-enabled")?.addEventListener("change", (e) => {
      projectConfig.storage.logs_enabled = e.target.checked;
    });
    document.getElementById("cfg-storage-gitignore")?.addEventListener("change", (e) => {
      projectConfig.storage.auto_gitignore = e.target.checked;
    });
    for (const el of elSettingsEnginesBody.querySelectorAll("[data-eng-scope]")) {
      el.addEventListener("change", () => {
        engines[Number(el.dataset.engScope)].scope = el.value;
        updatePluginBadges();
      });
    }
    for (const el of elSettingsEnginesBody.querySelectorAll("[data-eng-concurrency]")) {
      el.addEventListener("change", () => {
        engines[Number(el.dataset.engConcurrency)].concurrency = Number(el.value) || 4;
      });
    }
    for (const el of elSettingsEnginesBody.querySelectorAll("[data-eng-stories]")) {
      el.addEventListener("change", () => {
        engines[Number(el.dataset.engStories)].include_stories = el.checked;
      });
    }
    for (const el of elSettingsEnginesBody.querySelectorAll("[data-run-engine]")) {
      el.addEventListener("click", async () => {
        await saveProjectConfig(true);
        runVerification(el.dataset.runEngine);
      });
    }
  }

  // ---- TAB 2: Auth & Accounts ----
  if (elSettingsAuthBody) {
    const accountsHtml = accounts
      .map((acc, idx) => {
        const st = envStatusById.get(acc.id);
        const isGuest = acc.auth === "none" || acc.role === "guest";
        const missingEnvs = st?.missing_envs || [];
        const cardCls = st?.logged_in ? "logged-in" : !isGuest && !st?.env_ready ? "missing-env" : "";
        const envPill = isGuest
          ? `<span class="micro-tag">Kein Login nötig</span>`
          : st?.env_ready
            ? `<span class="micro-tag verified">✓ .env bereit</span>`
            : `<span class="micro-tag http-post">⚠ fehlt in .env${missingEnvs.length ? `: ${escapeHtml(missingEnvs.join(", "))}` : ""}</span>`;
        const sessPill = st?.logged_in
          ? `<span class="micro-tag verified">✓ Live-Session: ${escapeHtml(st.session_email || acc.id)} (${escapeHtml(st.session_app_role || acc.role)})</span>`
          : "";
        const loginFormHtml =
          liveLoginAccountOpen === acc.id
            ? `<div class="api-live-login-form">
                ${
                  authCfg.plugin === "better-auth"
                    ? `<input class="api-tester-input" data-manual-email="${idx}" type="email" placeholder="E-Mail-Adresse" />
                       <input class="api-tester-input" data-manual-pass="${idx}" type="password" placeholder="Passwort" />`
                    : `<input class="api-tester-input" data-manual-token="${idx}" type="password" placeholder="Bearer Token oder Cookie-String" />`
                }
                <button type="button" class="btn btn-primary btn-small" data-manual-submit="${idx}">Jetzt einloggen</button>
              </div>`
            : "";

        return `
          <div class="account-row-card ${cardCls}">
            <div class="account-row-top">
              <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
                <label class="compact-check inline">
                  <input type="checkbox" data-acc-enabled="${idx}" ${acc.enabled !== false ? "checked" : ""} />
                  <strong>${escapeHtml(acc.label || acc.id)}</strong>
                </label>
                <span class="micro-tag">${escapeHtml(acc.id)} · ${escapeHtml(acc.role)}</span>
                ${envPill}
                ${sessPill}
              </div>
              <div style="display:flex;align-items:center;gap:6px;">
                ${
                  !isGuest && st?.env_ready && !st?.logged_in
                    ? `<button type="button" class="btn btn-small" data-acc-env-login="${escapeHtml(acc.id)}">Auto-Login</button>`
                    : ""
                }
                ${
                  !isGuest && !st?.logged_in
                    ? `<button type="button" class="btn btn-small" data-acc-manual-toggle="${escapeHtml(acc.id)}">Login</button>`
                    : ""
                }
                ${
                  st?.logged_in
                    ? `<button type="button" class="btn btn-small btn-ghost" data-acc-logout="${escapeHtml(acc.id)}">Logout</button>`
                    : ""
                }
                ${
                  !isGuest
                    ? `<button type="button" class="btn btn-small btn-ghost" data-acc-remove="${idx}" title="Account entfernen">✕</button>`
                    : ""
                }
              </div>
            </div>
            ${
              !isGuest
                ? `<div class="plugin-field-row">
                    <div class="plugin-field">
                      <label>Anzeigename</label>
                      <input class="api-tester-input" type="text" data-acc-label="${idx}" value="${escapeHtml(acc.label || "")}" />
                    </div>
                    <div class="plugin-field" style="flex:0 1 110px;">
                      <label>Rolle</label>
                      <input class="api-tester-input" type="text" data-acc-role="${idx}" value="${escapeHtml(acc.role || "user")}" />
                    </div>
                    <div class="plugin-field" style="flex:0 1 155px;">
                      <label>Credential-Quelle</label>
                      <select class="api-tester-select" data-acc-auth="${idx}">
                        <option value="env" ${acc.auth === "env" ? "selected" : ""}>E-Mail + Passwort</option>
                        <option value="token_env" ${acc.auth === "token_env" ? "selected" : ""}>Token / Cookie</option>
                      </select>
                    </div>
                    ${
                      acc.auth === "token_env"
                        ? `<div class="plugin-field">
                            <label>Token .env-Key</label>
                            <input class="api-tester-input" type="text" data-acc-token-env="${idx}" value="${escapeHtml(acc.token_env || "")}" placeholder="VE_API_TOKEN" />
                          </div>`
                        : `<div class="plugin-field">
                            <label>E-Mail .env-Key</label>
                            <input class="api-tester-input" type="text" data-acc-email-env="${idx}" value="${escapeHtml(acc.email_env || "")}" placeholder="VE_USER_EMAIL" />
                          </div>
                          <div class="plugin-field">
                            <label>Passwort .env-Key</label>
                            <input class="api-tester-input" type="text" data-acc-pass-env="${idx}" value="${escapeHtml(acc.password_env || "")}" placeholder="VE_USER_PASSWORD" />
                          </div>`
                    }
                  </div>`
                : `<span class="mono-muted">Anonymer Gast-Account — prüft Auth-Guards (401/403) auf allen geschützten Routen.</span>`
            }
            ${loginFormHtml}
          </div>
        `;
      })
      .join("");

    elSettingsAuthBody.innerHTML = `
      <div class="settings-section-head">
        <div>
          <h3>Auth-Plugin &amp; Test-Accounts</h3>
          <p class="settings-section-sub">Alle aktivierten Accounts werden automatisch in der HTTP / API Engine geprüft und im Request-Runner angeboten.</p>
        </div>
        <span class="micro-tag verified">${escapeHtml(authCfg.plugin)}</span>
      </div>
      ${pluginsSaveMsg ? `<div class="drift-alert-box clean">${escapeHtml(pluginsSaveMsg)}</div>` : ""}
      ${liveLoginMessage ? `<div class="drift-alert-box">${escapeHtml(liveLoginMessage)}</div>` : ""}

      <div class="api-card">
        <div class="api-card-head">
          <span class="api-card-title">Auth-Provider (austauschbares Plugin)</span>
        </div>
        <div class="plugin-field-row">
          <div class="plugin-field">
            <label>Aktives Auth-Plugin</label>
            <select id="cfg-auth-plugin" class="api-tester-select">
              ${authPlugins.map((p) => `<option value="${escapeHtml(p.id)}" ${authCfg.plugin === p.id ? "selected" : ""}>${escapeHtml(p.name)}</option>`).join("")}
              <option value="none" ${authCfg.plugin === "none" ? "selected" : ""}>Deaktiviert</option>
            </select>
          </div>
          <div class="plugin-field">
            <label>Auth Base-URL</label>
            <input id="cfg-auth-baseurl" class="api-tester-input" type="text" value="${escapeHtml(authCfg.base_url || "http://localhost:3000")}" />
          </div>
          <div class="plugin-field">
            <label>Sign-In Pfad</label>
            <input id="cfg-auth-signin" class="api-tester-input" type="text" value="${escapeHtml(authCfg.sign_in_path || "/api/auth/sign-in/email")}" />
          </div>
          <div class="plugin-field">
            <label>Session-Check Pfad</label>
            <input id="cfg-auth-session" class="api-tester-input" type="text" value="${escapeHtml(authCfg.session_path || "/api/auth/get-session")}" />
          </div>
        </div>
      </div>

      <div class="api-card">
        <div class="api-card-head">
          <span class="api-card-title">Konfigurierte Test-Accounts (${accounts.length})</span>
          <button id="btn-add-account" type="button" class="btn btn-small">+ Account hinzufügen</button>
        </div>
        ${accountsHtml}
      </div>
    `;

    document.getElementById("cfg-auth-plugin")?.addEventListener("change", (e) => {
      projectConfig.plugins.auth.plugin = e.target.value;
      renderSettingsConfigPanels();
    });
    document.getElementById("cfg-auth-baseurl")?.addEventListener("input", (e) => {
      projectConfig.plugins.auth.base_url = e.target.value;
      apiLiveBaseUrl = e.target.value;
    });
    document.getElementById("cfg-auth-signin")?.addEventListener("input", (e) => {
      projectConfig.plugins.auth.sign_in_path = e.target.value;
    });
    document.getElementById("cfg-auth-session")?.addEventListener("input", (e) => {
      projectConfig.plugins.auth.session_path = e.target.value;
    });

    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-enabled]")) {
      el.addEventListener("change", () => { accounts[Number(el.dataset.accEnabled)].enabled = el.checked; });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-label]")) {
      el.addEventListener("input", () => { accounts[Number(el.dataset.accLabel)].label = el.value; });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-role]")) {
      el.addEventListener("input", () => { accounts[Number(el.dataset.accRole)].role = el.value; });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-auth]")) {
      el.addEventListener("change", () => {
        accounts[Number(el.dataset.accAuth)].auth = el.value;
        renderSettingsConfigPanels();
      });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-email-env]")) {
      el.addEventListener("input", () => { accounts[Number(el.dataset.accEmailEnv)].email_env = el.value || null; });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-pass-env]")) {
      el.addEventListener("input", () => { accounts[Number(el.dataset.accPassEnv)].password_env = el.value || null; });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-token-env]")) {
      el.addEventListener("input", () => { accounts[Number(el.dataset.accTokenEnv)].token_env = el.value || null; });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-remove]")) {
      el.addEventListener("click", () => {
        accounts.splice(Number(el.dataset.accRemove), 1);
        updatePluginBadges();
        renderSettingsConfigPanels();
      });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-env-login]")) {
      el.addEventListener("click", async () => {
        const accountId = el.dataset.accEnvLogin;
        el.disabled = true;
        el.textContent = "Logge ein…";
        liveLoginMessage = "";
        try {
          const res = await fetch("/api/live-auth/login", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ account_id: accountId, base_url: authCfg.base_url || apiLiveBaseUrl, use_env: true }),
          });
          const data = await res.json();
          if (data.live_auth) liveAuthStatus = data.live_auth;
          liveLoginMessage = data.ok
            ? `✓ Account „${accountId}“ echt eingeloggt als ${data.user?.email || accountId}`
            : `✗ ${data.error || "Login fehlgeschlagen"}`;
        } catch (err) {
          liveLoginMessage = `✗ ${err?.message || String(err)}`;
        }
        updatePluginBadges();
        renderSettingsConfigPanels();
      });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-manual-toggle]")) {
      el.addEventListener("click", () => {
        const id = el.dataset.accManualToggle;
        liveLoginAccountOpen = liveLoginAccountOpen === id ? null : id;
        liveLoginMessage = "";
        renderSettingsConfigPanels();
      });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-manual-submit]")) {
      el.addEventListener("click", async () => {
        const idx = Number(el.dataset.manualSubmit);
        const acc = accounts[idx];
        const email = elSettingsAuthBody.querySelector(`[data-manual-email="${idx}"]`)?.value || "";
        const password = elSettingsAuthBody.querySelector(`[data-manual-pass="${idx}"]`)?.value || "";
        const token = elSettingsAuthBody.querySelector(`[data-manual-token="${idx}"]`)?.value || "";
        el.disabled = true;
        el.textContent = "Melde an…";
        try {
          const res = await fetch("/api/live-auth/login", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              account_id: acc.id,
              base_url: authCfg.base_url || apiLiveBaseUrl,
              plugin: authCfg.plugin,
              email,
              password,
              token,
            }),
          });
          const data = await res.json();
          if (data.live_auth) liveAuthStatus = data.live_auth;
          if (data.ok) {
            liveLoginAccountOpen = null;
            liveLoginMessage = `✓ Account „${acc.label}“ echt eingeloggt (${data.user?.email || acc.id})`;
          } else {
            liveLoginMessage = `✗ ${data.error || "Login fehlgeschlagen"}`;
          }
        } catch (err) {
          liveLoginMessage = `✗ ${err?.message || String(err)}`;
        }
        updatePluginBadges();
        renderSettingsConfigPanels();
      });
    }
    for (const el of elSettingsAuthBody.querySelectorAll("[data-acc-logout]")) {
      el.addEventListener("click", async () => {
        const accountId = el.dataset.accLogout;
        const res = await fetch("/api/live-auth/logout", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ account_id: accountId }),
        });
        if (res.ok) liveAuthStatus = await res.json();
        liveLoginMessage = `Live-Session für „${accountId}“ beendet.`;
        updatePluginBadges();
        renderSettingsConfigPanels();
      });
    }

    document.getElementById("btn-add-account")?.addEventListener("click", () => {
      const num = accounts.length + 1;
      accounts.push({
        id: `account_${num}`,
        label: `Neuer Account ${num}`,
        role: "user",
        auth: "env",
        email_env: `VE_USER_${num}_EMAIL`,
        password_env: `VE_USER_${num}_PASSWORD`,
        token_env: null,
        enabled: true,
      });
      updatePluginBadges();
      renderSettingsConfigPanels();
    });
  }
}

async function saveProjectConfig(silent = false) {
  if (!projectConfig) return;
  if (btnPluginsSave) {
    btnPluginsSave.disabled = true;
    btnPluginsSave.textContent = "Speichere…";
  }
  try {
    const res = await fetch("/api/config", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(projectConfig),
    });
    const data = await res.json();
    if (res.ok && data.ok) {
      projectConfig = data.config;
      if (engineState) {
        engineState.config = data.config;
        if (data.spec) engineState.spec = data.spec;
        if (engineState.manifest) engineState.manifest.config = data.config;
      }
      if (data.live_auth) liveAuthStatus = data.live_auth;
      const httpEng = getHttpEngineConfig();
      if (httpEng?.base_url) apiLiveBaseUrl = httpEng.base_url;
      if (!silent) pluginsSaveMsg = "✓ auon.config.json gespeichert, Runtime-Module & Account-Status aktualisiert.";
      updatePluginBadges();
      fetchWatchStatus(false);
      renderHeaderAndDiagnostics();
      renderExplorer();
      renderStatusView();
      renderApiView();
      renderBrowserView();
      renderSettingsConfigPanels();
    } else if (!silent) {
      pluginsSaveMsg = `✗ ${data.error || "Speichern fehlgeschlagen"}`;
      renderSettingsConfigPanels();
    }
  } finally {
    if (btnPluginsSave) {
      btnPluginsSave.disabled = false;
      btnPluginsSave.textContent = "💾 auon.config.json speichern";
    }
  }
}

function renderStoryRunnerCard() {
  if (!elStoryRunnerCard) return;
  if (!activeStory) {
    elStoryRunnerCard.classList.add("hidden");
    return;
  }
  elStoryRunnerCard.classList.remove("hidden");
  elStoryCardTitle.textContent = activeStory.title;
  const envEntries = Object.entries(activeStory.env_overrides || {}).map(([k, v]) => `${k}=${v}`).join(", ");
  elStoryCardMeta.textContent = `${activeStory.feature} · ${activeStory.target_kind === "page" ? activeStory.target : `<${activeStory.target} />`}${envEntries ? ` · .env: ${envEntries}` : ""}`;

  elStoryStepsList.innerHTML = "";
  for (let i = 0; i < (activeStory.steps || []).length; i++) {
    const step = activeStory.steps[i];
    const st = storyStepStates[i];
    const icon = st?.status === "pass" ? "✓" : st?.status === "fail" ? "✗" : st?.status === "running" ? "●" : `${i + 1}.`;
    const li = document.createElement("li");
    li.className = `story-step-row ${st?.status || ""}`;
    li.innerHTML = `<span>${icon}</span><span>${escapeHtml(formatStoryStepLabel(step))}</span><span class="story-step-detail" title="${escapeHtml(st?.detail || "")}">${escapeHtml(st?.detail || "")}</span>`;
    elStoryStepsList.appendChild(li);
  }
}

async function selectStoryEntry(story, autoPlay = false) {
  activeStory = story;
  storyStepStates = {};
  autoPlayStoryAfterLoad = autoPlay;
  renderStoryRunnerCard();
  switchInspectorTab("branches");

  const targetBadge = story.target_kind === "page" ? `PAGE · ${story.target}` : `<${story.target} />`;
  const targetRoute = story.target_kind === "page" ? story.target : `/__component/${story.target}`;
  const { seq, signal } = beginOptimisticNavigation(
    {
      kind: "story",
      id: story.id,
      badge: targetBadge,
      route: targetRoute,
    },
    `Lade Story: ${story.title}`,
    story.target_file || targetRoute
  );

  try {
    const res = await fetch("/api/select-story", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ story_id: story.id }),
      signal,
    });
    if (seq !== navSeq) return;
    const data = await res.json();
    if (seq !== navSeq) return;
    if (!res.ok || data.error) {
      pendingNav = null;
      hideStageLoader();
      renderExplorer();
      showStageBanner(`<span><strong>Story-Mount fehlgeschlagen:</strong> ${escapeHtml(data.error || `HTTP ${res.status}`)}</span>`, true);
      return;
    }
    pendingNav = null;
    engineState = data;
    syncEnvDraftFromEngine();
    sandboxSnapshot = null;
    showStageLoader(`Rendere ${targetBadge}…`, "Sandbox wird initialisiert…");
    iframe.src = `/sandbox/frame.html?t=${Date.now()}`;
    renderAll();
    showStageBanner(`<span><strong>User Story geladen:</strong> ${escapeHtml(story.title)} — klicke rechts auf <strong>▶ Live abspielen</strong> für Schritt-für-Schritt-Ausführung.</span>`);
  } catch (err) {
    if (err?.name === "AbortError" || seq !== navSeq) return;
    pendingNav = null;
    hideStageLoader();
    renderExplorer();
    showStageBanner(`<span><strong>Netzwerkfehler:</strong> ${escapeHtml(err.message || String(err))}</span>`, true);
  }
}

async function selectComponentEntry(componentName, filePath = "") {
  activeStory = null;
  storyStepStates = {};
  renderStoryRunnerCard();
  // Fast path: if component is already mounted in the current bundle, just navigate without rebuilding!
  const already =
    !engineState?.manifest?.selected_page &&
    (engineState?.manifest?.components || []).find(
      (c) => c.name === componentName && (!filePath || c.file_path === filePath)
    );
  if (already) {
    activeApiRoute = null;
    activeBrowserTarget = null;
    activeGlobalView = "workbench";
    statusViewOpen = false;
    settingsViewOpen = false;
    if (activeEngineTab !== "ve-core") setEngineTab("ve-core", false);
    syncLayoutChrome();
    if (activeNavAbort) {
      try { activeNavAbort.abort(); } catch {}
    }
    navSeq++;
    pendingNav = null;
    hideStageLoader();
    hideStageBanner();
    sendSandbox({ cmd: "reset", route: already.route });
    renderRoutes();
    renderExplorer();
    renderBranchController();
    renderPropsEditor();
    syncPermalink("push");
    return;
  }

  const label = componentName ? `<${componentName} />` : "Verifizierte Komponenten";
  const { seq, signal } = beginOptimisticNavigation(
    {
      kind: "component",
      name: componentName,
      filePath,
      badge: label,
      route: componentName ? `/__component/${componentName}` : "/",
    },
    `Lade ${label}…`,
    filePath || "Deterministische Komponenten-Sandbox"
  );

  try {
    const res = await fetch("/api/select-component", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ component: componentName, file_path: filePath }),
      signal,
    });
    if (seq !== navSeq) return;
    const data = await res.json();
    if (seq !== navSeq) return;
    if (!res.ok || data.error) {
      pendingNav = null;
      hideStageLoader();
      renderExplorer();
      showStageBanner(
        `<strong>Mount fehlgeschlagen für &lt;${escapeHtml(componentName)} /&gt;:</strong> ${escapeHtml(data.error || `HTTP ${res.status}`)}`,
        true
      );
      return;
    }
    pendingNav = null;
    engineState = data;
    sandboxSnapshot = null;
    showStageLoader(`Rendere ${label}…`, "Sandbox wird initialisiert…");
    iframe.src = `/sandbox/frame.html?t=${Date.now()}`;
    renderAll();
  } catch (err) {
    if (err?.name === "AbortError" || seq !== navSeq) return;
    pendingNav = null;
    hideStageLoader();
    renderExplorer();
    showStageBanner(`<strong>Netzwerkfehler:</strong> ${escapeHtml(err.message || String(err))}`, true);
  }
}

function renderRoutes() {
  if (!engineState) return;
  if (activeApiRoute) {
    elActiveEntryBadge.textContent = `API · ${activeApiRoute.route}`;
    elActiveEntryBadge.title = activeApiRoute.file_path;
    elCurrentRoute.textContent = activeApiRoute.file_path;
    elRouteTabs.innerHTML = "";
    return;
  }
  if (activeBrowserTarget) {
    elActiveEntryBadge.textContent = `CHROMIUM · ${activeBrowserTarget.route}`;
    elActiveEntryBadge.title = activeBrowserTarget.file_path;
    elCurrentRoute.textContent = activeBrowserTarget.file_path;
    elRouteTabs.innerHTML = "";
    return;
  }
  const activeRoute = sandboxSnapshot?.route || engineState.manifest.default_route;
  elCurrentRoute.textContent = activeRoute + safeDecode(sandboxSnapshot?.search || "");

  const selectedPage = engineState.manifest?.selected_page;
  const entry = getActiveComponentEntry();
  if (selectedPage) {
    elActiveEntryBadge.textContent = `PAGE · ${selectedPage.component_name || selectedPage.route}`;
    elActiveEntryBadge.title = selectedPage.file_path;
  } else if (entry) {
    elActiveEntryBadge.textContent = `<${entry.name} />`;
    elActiveEntryBadge.title = entry.file_path;
  } else {
    elActiveEntryBadge.textContent = activeRoute;
    elActiveEntryBadge.title = "";
  }

  elRouteTabs.innerHTML = "";
  const mounted = engineState.manifest.components || [];
  const hasSelectedPage = Boolean(engineState.manifest?.selected_page);
  // Component & page switching live cleanly in the left Entry-Point Explorer; only show quick route tabs for tiny multi-page apps
  if (!hasSelectedPage && mounted.length === 0 && (engineState.manifest.routes || []).length > 1) {
    for (const r of (engineState.manifest.routes || []).slice(0, 6)) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `route-tab ${r.route === activeRoute ? "active" : ""}`;
      btn.textContent = r.route;
      btn.addEventListener("click", () => sendSandbox({ cmd: "navigate", route: r.route }));
      elRouteTabs.appendChild(btn);
    }
  }
}

function formatExpectationsForOutcome(effectName, outcomeName) {
  if (!engineState) return "";
  const formatEffects = (effects) =>
    effects
      .map((e) => {
        if (e.kind === "route") return `route "${e.path}"`;
        if (e.kind === "show_slot")
          return e.contains_field ? `show ${e.slot}(${e.contains_field})` : `show ${e.slot}`;
        if (e.kind === "show_text") return `show "${e.text}"`;
        if (e.kind === "not_called") return `!${e.function}`;
        if (e.kind === "called") return `call ${e.function}`;
        return e.expression || e.kind;
      })
      .join(", ");

  for (const comp of engineState.spec.ui_components) {
    for (const act of comp.actions) {
      if (effectName && act.target_function !== effectName) continue;
      const br = act.branches.find((b) => b.outcome === outcomeName);
      if (br) return formatEffects(br.effects);
    }
  }
  return "";
}

function getEffectsForActiveComponent() {
  const allEffects = engineState?.manifest?.effects || [];
  if (!elChkScopeActive.checked) return allEffects;
  const activeEntry = getActiveComponentEntry();
  const activeSpec = getActiveComponentSpec();
  if (!activeEntry || !activeSpec) return allEffects;

  const wantedNames = new Set();
  for (const act of activeSpec.actions || []) {
    if (act.target_function) wantedNames.add(act.target_function);
    for (const br of act.branches || []) {
      for (const k of Object.keys(br.with_effects || {})) wantedNames.add(k);
    }
  }
  for (const f of activeEntry.detected_fetches || []) wantedNames.add(f);
  for (const m of activeEntry.detected_members || []) wantedNames.add(m);
  for (const fn of activeSpec.extracted_ui?.called_functions || []) wantedNames.add(fn);

  const filtered = allEffects.filter(
    (e) =>
      wantedNames.has(e.function_name) ||
      (e.member_path && wantedNames.has(e.member_path)) ||
      (e.http_method && e.url_pattern && wantedNames.has(`${e.http_method} ${e.url_pattern}`))
  );
  return filtered;
}

function renderBranchController() {
  if (!engineState) return;
  const activeEntry = getActiveComponentEntry();
  const activeSpec = getActiveComponentSpec();
  const scopeActive = elChkScopeActive.checked;

  const selectedPage = engineState.manifest?.selected_page;
  if (activeApiRoute) {
    elActiveCompSummary.innerHTML = `
      <div class="context-card-top">
        <span class="context-comp-name">API ${escapeHtml(activeApiRoute.route)}</span>
        <span class="micro-tag ${activeApiRoute.requires_auth ? "verified" : ""}">${activeApiRoute.requires_auth ? "🔒 Auth-Guard" : "Public API"}</span>
      </div>
      <div class="context-comp-path" title="${escapeHtml(activeApiRoute.file_path)}">${escapeHtml(activeApiRoute.file_path)}</div>
    `;
    elShortcutsBlock.classList.add("hidden");
    elEffectBranches.innerHTML = `<div class="empty-hint">API-Route aktiv. Prüfe diese Route direkt links im <strong>API-Inspector</strong> oder teste beliebige Requests live mit Guest / User / Admin-Session.</div>`;
    elTabCountBranches.textContent = "0";
    return;
  }
  if (selectedPage) {
    elActiveCompSummary.innerHTML = `
      <div class="context-card-top">
        <span class="context-comp-name">Page ${escapeHtml(selectedPage.route)}</span>
        <span class="micro-tag rsc">${selectedPage.is_async_rsc ? "FULL PAGE · RSC" : "FULL PAGE"}</span>
      </div>
      <div class="context-comp-path" title="${escapeHtml(selectedPage.file_path)}">${escapeHtml(selectedPage.file_path)}</div>
    `;
  } else if (activeEntry) {
    const hasContract = Boolean(activeSpec?.actions?.length);
    const badge = hasContract
      ? `<span class="micro-tag verified">★ Contract aktiv</span>`
      : `<span class="micro-tag">Auto-Discovery</span>`;
    elActiveCompSummary.innerHTML = `
      <div class="context-card-top">
        <span class="context-comp-name">&lt;${escapeHtml(activeEntry.name)} /&gt;</span>
        ${badge}
      </div>
      <div class="context-comp-path" title="${escapeHtml(activeEntry.file_path)}">${escapeHtml(activeEntry.file_path)}</div>
    `;
  } else {
    elActiveCompSummary.innerHTML = `<div class="mono-muted">Route-Modus aktiv</div>`;
  }

  // Filter scenarios to active component (when scoped)
  const allScenarios = engineState.manifest.scenarios || [];
  const scopedScenarios =
    scopeActive && activeEntry
      ? allScenarios.filter((s) => s.component === activeEntry.name)
      : allScenarios;

  // 1. Client-side shortcuts
  elClientShortcuts.innerHTML = "";
  const invalidScenarios = scopedScenarios.filter((s) => !s.injected_outcome);
  for (const sc of invalidScenarios) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "btn btn-small";
    btn.textContent = `Simuliere: ${sc.outcome}`;
    btn.addEventListener("click", () => {
      sendSandbox({ cmd: "reset", route: sc.route });
      setTimeout(() => sendSandbox({ cmd: "fill_and_submit", inputs: sc.inputs }), 50);
    });
    elClientShortcuts.appendChild(btn);
  }

  const validScenario = scopedScenarios.find((s) => s.injected_outcome);
  if (validScenario) {
    const btnValid = document.createElement("button");
    btnValid.type = "button";
    btnValid.className = "btn btn-small";
    btnValid.textContent = "Gültige Eingaben + Submit";
    btnValid.addEventListener("click", () => {
      sendSandbox({ cmd: "reset", route: validScenario.route });
      setTimeout(() => sendSandbox({ cmd: "fill_and_submit", inputs: validScenario.inputs }), 50);
    });
    elClientShortcuts.appendChild(btnValid);
  }
  elShortcutsBlock.classList.toggle("hidden", elClientShortcuts.children.length === 0);

  // 2. Effect Branches grouped by effect boundary
  const effects = getEffectsForActiveComponent();
  const totalBranchCount = effects.reduce((acc, e) => acc + (e.outcomes?.length || 0), 0);
  elTabCountBranches.textContent = String(totalBranchCount);

  elEffectBranches.innerHTML = "";
  if (effects.length === 0) {
    elEffectBranches.innerHTML = `<div class="empty-hint">Diese Komponente ruft keine erkannten Async-Effekte auf. Du kannst sie direkt links in der Sandbox testen oder Props / <code>.env</code>-Variablen verändern.</div>`;
    return;
  }

  for (const eff of effects) {
    if (!preselectedBranch[eff.function_name] && eff.outcomes[0]) {
      preselectedBranch[eff.function_name] = eff.outcomes[0].name;
    }

    const group = document.createElement("div");
    group.className = "effect-group";
    const kindLabel =
      eff.kind === "fetch"
        ? "FETCH"
        : eff.kind === "member_proxy"
          ? "CLIENT PROXY"
          : "SERVER ACTION / FN";
    group.innerHTML = `
      <div class="effect-group-head">
        <span>${escapeHtml(eff.function_name)}</span>
        <span class="micro-tag">${kindLabel}</span>
      </div>
    `;
    const body = document.createElement("div");
    body.className = "effect-group-body";

    for (const out of eff.outcomes) {
      const key = `${eff.function_name}:${out.name}`;
      if (!customPayloads[key]) {
        customPayloads[key] = structuredClone(out.symbolic_payload);
      }

      const card = document.createElement("div");
      const isSelected = currentMode === "preselect" && preselectedBranch[eff.function_name] === out.name;
      card.className = `branch-item ${isSelected ? "selected" : ""}`;

      const expectTxt = formatExpectationsForOutcome(eff.function_name, out.name);
      const top = document.createElement("div");
      top.className = "branch-top";
      top.innerHTML = `<span class="branch-name">→ ${escapeHtml(out.name)}</span>
        <span class="branch-expect" title="${escapeHtml(expectTxt)}">${escapeHtml(expectTxt)}</span>`;
      card.appendChild(top);

      const editableFields = (out.fields || []).filter(
        (f) => customPayloads[key] && typeof customPayloads[key][f.name] === "string"
      );
      if (editableFields.length > 0) {
        const fieldsRow = document.createElement("div");
        fieldsRow.className = "branch-fields";
        for (const f of editableFields) {
          const label = document.createElement("label");
          label.className = "field-chip";
          label.innerHTML = `<span>${escapeHtml(f.name)}:</span>`;
          const inp = document.createElement("input");
          inp.type = "text";
          inp.value = String(customPayloads[key][f.name] ?? "");
          inp.addEventListener("input", () => {
            customPayloads[key][f.name] = inp.value;
            if (preselectedBranch[eff.function_name] === out.name) {
              sendSandbox({
                cmd: "set_preselect",
                effectName: eff.function_name,
                selection: { outcome: out.name, payload: customPayloads[key] },
              });
            }
          });
          label.appendChild(inp);
          fieldsRow.appendChild(label);
        }
        card.appendChild(fieldsRow);
      }

      const actions = document.createElement("div");
      actions.className = "branch-actions";

      const targetScenario =
        scopedScenarios.find(
          (s) => s.target_effect === eff.function_name && s.injected_outcome === out.name
        ) || validScenario;

      if (targetScenario) {
        const btnRun = document.createElement("button");
        btnRun.type = "button";
        btnRun.className = "btn btn-small";
        btnRun.textContent = "Ausführen";
        btnRun.addEventListener("click", () => {
          sendSandbox({ cmd: "reset", route: targetScenario.route });
          sendSandbox({
            cmd: "set_oneshot",
            effectName: eff.function_name,
            selection: { outcome: out.name, payload: customPayloads[key] },
          });
          setTimeout(() => sendSandbox({ cmd: "fill_and_submit", inputs: targetScenario.inputs }), 50);
        });
        actions.appendChild(btnRun);
      }

      const btnPick = document.createElement("button");
      btnPick.type = "button";
      btnPick.className = "btn btn-small btn-ghost";
      btnPick.textContent = isSelected ? "Vorgewählt ✓" : "Vorwählen";
      btnPick.addEventListener("click", () => {
        setMode("preselect");
        preselectedBranch[eff.function_name] = out.name;
        sendSandbox({
          cmd: "set_preselect",
          effectName: eff.function_name,
          selection: { outcome: out.name, payload: customPayloads[key] },
        });
        renderBranchController();
      });
      actions.appendChild(btnPick);

      card.appendChild(actions);
      body.appendChild(card);
    }

    // Resilience Throw Exception card
    if (validScenario) {
      const throwCard = document.createElement("div");
      throwCard.className = "branch-item";
      throwCard.innerHTML = `<div class="branch-top">
        <span class="branch-name">→ throw Error</span>
        <span class="branch-expect">Resilience-Check</span>
      </div>`;
      const btnThrow = document.createElement("button");
      btnThrow.type = "button";
      btnThrow.className = "btn btn-small";
      btnThrow.textContent = "Exception simulieren";
      btnThrow.addEventListener("click", () => {
        sendSandbox({ cmd: "reset", route: validScenario.route });
        sendSandbox({
          cmd: "set_oneshot",
          effectName: eff.function_name,
          selection: { outcome: "throw", throwError: "«SimulatedRuntimeException»" },
        });
        setTimeout(() => sendSandbox({ cmd: "fill_and_submit", inputs: validScenario.inputs }), 50);
      });
      const actRow = document.createElement("div");
      actRow.className = "branch-actions";
      actRow.appendChild(btnThrow);
      throwCard.appendChild(actRow);
      body.appendChild(throwCard);
    }

    group.appendChild(body);
    elEffectBranches.appendChild(group);
  }
}

function renderPropsEditor() {
  if (!engineState || !elPropsSection || !elPropsEditor) return;
  const compEntry = getActiveComponentEntry();
  if (!compEntry) {
    if (elTabCountProps) elTabCountProps.textContent = "0";
    elPropsEditor.innerHTML = `<div class="mono-muted">Keine isolierte Komponente aktiv.</div>`;
    return;
  }
  const currentProps = sandboxSnapshot?.componentProps?.[compEntry.name] || compEntry.props || {};
  const entries = Object.entries(currentProps).filter(([, v]) => typeof v !== "object" || v === null);
  if (elTabCountProps) elTabCountProps.textContent = String(entries.length);
  elPropsEditor.innerHTML = "";
  if (entries.length === 0) {
    elPropsEditor.innerHTML = `<div class="mono-muted">Keine primitiven Props für &lt;${escapeHtml(compEntry.name)} /&gt;.</div>`;
    return;
  }
  for (const [k, v] of entries) {
    if (typeof v === "boolean") {
      const lbl = document.createElement("label");
      lbl.className = "prop-toggle";
      lbl.innerHTML = `<span>${escapeHtml(k)}</span>`;
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.checked = v;
      cb.addEventListener("change", () => {
        const next = { ...currentProps, [k]: cb.checked };
        sendSandbox({ cmd: "set_props", component: compEntry.name, props: next });
      });
      lbl.appendChild(cb);
      elPropsEditor.appendChild(lbl);
    } else {
      const lbl = document.createElement("label");
      lbl.className = "field-chip";
      lbl.innerHTML = `<span>${escapeHtml(k)}:</span>`;
      const inp = document.createElement("input");
      inp.type = "text";
      inp.value = String(v ?? "");
      inp.addEventListener("change", () => {
        const next = { ...currentProps, [k]: inp.value };
        sendSandbox({ cmd: "set_props", component: compEntry.name, props: next });
      });
      lbl.appendChild(inp);
      elPropsEditor.appendChild(lbl);
    }
  }
}

function renderEnvEditor() {
  if (!engineState) return;
  const query = (elEnvSearch.value || "").trim().toLowerCase();
  const discovered = engineState.spec?.env_vars || [];
  const discoveredMap = new Map(discovered.map((e) => [e.name, e]));

  const allVars = [...discovered];
  for (const k of customEnvKeys) {
    if (!discoveredMap.has(k)) {
      allVars.push({
        name: k,
        is_public: k.startsWith("NEXT_PUBLIC_"),
        is_feature_flag: k.startsWith("FEATURE_") || k.endsWith("_ENABLED"),
        is_secret: false,
        default_value: null,
        used_in: ["Benutzerdefiniert"],
      });
    }
  }

  const filtered = query
    ? allVars.filter(
        (v) =>
          v.name.toLowerCase().includes(query) ||
          (v.used_in || []).some((u) => u.toLowerCase().includes(query))
      )
    : allVars;

  const buckets = [
    {
      id: "flags",
      title: "Feature-Flags",
      open: true,
      items: filtered.filter((v) => v.is_feature_flag),
    },
    {
      id: "public",
      title: "NEXT_PUBLIC_* (Client)",
      open: true,
      items: filtered.filter((v) => !v.is_feature_flag && v.is_public),
    },
    {
      id: "runtime",
      title: "Weitere Runtime-Variablen",
      open: query.length > 0,
      items: filtered.filter((v) => !v.is_feature_flag && !v.is_public && !v.is_secret),
    },
    {
      id: "secrets",
      title: "Secrets (nur Platzhalter, nicht aus .env geladen)",
      open: false,
      items: filtered.filter((v) => v.is_secret),
    },
  ];

  elEnvGroups.innerHTML = "";
  for (const b of buckets) {
    if (b.items.length === 0) continue;
    const details = document.createElement("details");
    details.className = "env-group";
    details.open = b.open || query.length > 0;

    const sum = document.createElement("summary");
    sum.innerHTML = `<span>${escapeHtml(b.title)}</span><span class="tab-count">${b.items.length}</span>`;
    details.appendChild(sum);

    const rows = document.createElement("div");
    rows.className = "env-rows";

    for (const ev of b.items) {
      const currentVal = envDraft[ev.name] ?? ev.default_value ?? "";
      const defaultVal = ev.default_value ?? "";
      const isModified =
        (envDraft[ev.name] !== undefined && envDraft[ev.name] !== defaultVal) ||
        (customEnvKeys.includes(ev.name));

      const row = document.createElement("div");
      row.className = `env-row ${isModified ? "modified" : ""}`;

      const top = document.createElement("div");
      top.className = "env-row-top";
      top.innerHTML = `<span class="env-key" title="${escapeHtml(ev.name)}">${escapeHtml(ev.name)}</span>`;

      if (ev.is_feature_flag) {
        const isOn = String(currentVal).toLowerCase() !== "false" && currentVal !== "0";
        const sw = document.createElement("label");
        sw.className = "flag-switch";
        const cb = document.createElement("input");
        cb.type = "checkbox";
        cb.checked = isOn;
        const lblTxt = document.createElement("span");
        lblTxt.textContent = isOn ? "true" : "false";
        cb.addEventListener("change", () => {
          const nextVal = cb.checked ? "true" : "false";
          envDraft[ev.name] = nextVal;
          lblTxt.textContent = nextVal;
          envDirty = true;
          row.classList.toggle("modified", nextVal !== (ev.default_value ?? "true"));
          updateEnvIndicators();
        });
        sw.appendChild(cb);
        sw.appendChild(lblTxt);
        top.appendChild(sw);
        row.appendChild(top);
      } else {
        row.appendChild(top);
        const inp = document.createElement("input");
        inp.type = "text";
        inp.className = "mono-input";
        inp.value = currentVal;
        inp.placeholder = ev.is_secret
          ? "Nur Test-Dummy eingeben…"
          : ev.default_value
            ? `Standard: ${ev.default_value}`
            : "(nicht gesetzt)";
        inp.addEventListener("input", () => {
          envDraft[ev.name] = inp.value;
          envDirty = true;
          row.classList.toggle("modified", inp.value !== defaultVal);
          updateEnvIndicators();
        });
        row.appendChild(inp);
      }

      if (ev.used_in && ev.used_in.length > 0) {
        const used = document.createElement("div");
        used.className = "env-used";
        used.title = ev.used_in.join(", ");
        used.textContent = `Verwendet in: ${ev.used_in.slice(0, 2).join(", ")}${ev.used_in.length > 2 ? ` +${ev.used_in.length - 2}` : ""}`;
        row.appendChild(used);
      }

      rows.appendChild(row);
    }

    details.appendChild(rows);
    elEnvGroups.appendChild(details);
  }

  updateEnvIndicators();
}

function renderInterceptGate() {
  const pending = sandboxSnapshot?.pendingIntercept;
  if (!pending) {
    elGate.classList.add("hidden");
    elSyncDot.textContent = sandboxSnapshot?.dom?.submitting ? "SUBMITTING" : "BEREIT";
    elSyncDot.classList.remove("paused");
    return;
  }

  elSyncDot.textContent = "PAUSIERT · BRANCH WÄHLEN";
  elSyncDot.classList.add("paused");
  elGate.classList.remove("hidden");

  const maskedArgs = (pending.args || []).map((a, idx) => {
    if (idx === 1 && typeof a === "string") {
      return `"${"•".repeat(Math.min(a.length, 10))}"`;
    }
    if (a && typeof a === "object" && !Array.isArray(a) && "password" in a) {
      return JSON.stringify({ ...a, password: "•".repeat(Math.min(String(a.password || "").length, 10)) });
    }
    return JSON.stringify(a);
  });
  elGateCall.textContent = `${pending.effectName}(${maskedArgs.join(", ")})`;

  elGateButtons.innerHTML = "";
  for (const out of pending.outcomes || []) {
    const key = `${pending.effectName}:${out.name}`;
    const payload = customPayloads[key] || out.symbolic_payload;
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `gate-branch-btn ${out.name === "ok" ? "ok" : ""}`;
    btn.textContent = out.name;
    btn.addEventListener("click", () => {
      sendSandbox({ cmd: "resolve_pending", outcome: out.name, payload });
    });
    elGateButtons.appendChild(btn);
  }

  const throwBtn = document.createElement("button");
  throwBtn.type = "button";
  throwBtn.className = "gate-branch-btn throw";
  throwBtn.textContent = "throw Error";
  throwBtn.addEventListener("click", () => {
    sendSandbox({
      cmd: "resolve_pending",
      outcome: "throw",
      payload: null,
      throwError: "«SimulatedRuntimeException»",
    });
  });
  elGateButtons.appendChild(throwBtn);
}

function renderVerifyResults() {
  const sections = [
    { title: "Business-Logik-Regeln (@case)", report: engineState?.logic_report },
    { title: "API-Routen & Contract-Drift (Real Handlers)", report: engineState?.api_report },
    { title: "End-to-End User Stories (@story)", report: engineState?.story_report },
    { title: "UI Branch-Orakel (@ui.action)", report: engineState?.driver_report },
    { title: "Browser Engine (Chromium)", report: engineState?.browser_report },
  ].filter((s) => s.report);

  elVerifyResults.innerHTML = "";
  if (sections.length === 0) {
    elVerifySummary.textContent = "Klicke „Alles prüfen“ für Logik-, Story- & Branch-Orakel";
    return;
  }

  const totalPassed = sections.reduce((acc, s) => acc + s.report.passed_branches, 0);
  const totalAll = sections.reduce((acc, s) => acc + s.report.total_branches, 0);
  elVerifySummary.textContent = `${totalPassed}/${totalAll} Checks bestanden`;

  for (const sec of sections) {
    const dr = sec.report;
    const head = document.createElement("div");
    head.className = "oracle-group-title";
    head.innerHTML = `<span>${escapeHtml(sec.title)}</span><span>${dr.passed_branches}/${dr.total_branches}</span>`;
    elVerifyResults.appendChild(head);

    for (const r of dr.results) {
      const details = document.createElement("details");
      details.className = `verify-row ${r.passed ? "pass" : "fail"}`;
      details.open = !r.passed;

      const statusBadge = r.passed
        ? `<span class="pill pill-pass">PASS</span>`
        : `<span class="pill pill-fail">${escapeHtml(r.blame || "FAIL")}</span>`;

      details.innerHTML = `
        <summary>
          <span><strong>${escapeHtml(r.component)}</strong> · ${escapeHtml(r.outcome)}</span>
          <span>${r.duration_ms}ms ${statusBadge}</span>
        </summary>
        <ul class="verify-checks">
          ${r.checks
            .map(
              (c) =>
                `<li class="${c.passed ? "pass" : "fail"}">${c.passed ? "✓" : "✗"} <strong>${escapeHtml(c.label)}</strong>: ${escapeHtml(c.detail)}</li>`
            )
            .join("")}
        </ul>
        ${renderHttpExchangeHtml(r, true)}
      `;
      elVerifyResults.appendChild(details);
    }
  }
}

function renderTrace() {
  const allTrace = sandboxSnapshot?.trace || [];
  elTabCountTrace.textContent = String(allTrace.length);
  const flowId = sandboxSnapshot?.flowId || "flow_interactive";
  elTraceMeta.textContent = `flow_id: ${flowId} · ${allTrace.length} Events`;

  const filtered = allTrace.filter((t) => {
    if (activeTraceFilter === "all") return true;
    if (activeTraceFilter === "effect") return t.kind === "effect" || t.kind === "branch" || t.kind === "intercept";
    if (activeTraceFilter === "route") return t.kind === "route";
    if (activeTraceFilter === "error") return t.kind === "error";
    return true;
  });

  elTraceLog.innerHTML = "";
  if (filtered.length === 0) {
    elTraceLog.innerHTML = `<div class="empty-hint">Noch keine Trace-Events${activeTraceFilter !== "all" ? ` im Filter „${activeTraceFilter}“` : ""}.</div>`;
    return;
  }
  for (const t of filtered) {
    const row = document.createElement("div");
    row.className = "trace-row";
    const tagClass = t.kind === "intercept" ? "intercept" : t.kind === "error" ? "error" : t.phase;
    row.innerHTML = `
      <span class="trace-time">+${t.atMs}ms</span>
      <span class="trace-tag ${tagClass}">${escapeHtml(t.kind)}</span>
      <span>${escapeHtml(t.message)}</span>
    `;
    elTraceLog.appendChild(row);
  }
  elTraceLog.scrollTop = elTraceLog.scrollHeight;
}

function setMode(mode) {
  currentMode = mode;
  btnModePause.classList.toggle("active", mode === "pause");
  btnModePreselect.classList.toggle("active", mode === "preselect");
  sendSandbox({ cmd: "set_mode", mode });
}

function renderAll() {
  syncLayoutChrome();
  renderHeaderAndDiagnostics();
  renderExplorer();
  renderRoutes();
  renderStoryRunnerCard();
  renderBranchController();
  renderPropsEditor();
  renderEnvEditor();
  renderVerifyResults();
  renderStatusView();
  renderDocsView();
  renderApiView();
  renderBrowserView();
  if (settingsViewOpen) renderSettingsConfigPanels();
  renderTrace();
}

function openStatusView(tab = null) {
  switchGlobalView("status", tab ? { statusTab: tab } : {});
}

function closeStatusView() {
  if (activeGlobalView === "status") {
    switchGlobalView("workbench");
  }
}

function renderStatusView() {
  if (!engineState || !elStatusView) return;
  const allComps = getAllMountableComponents();
  const pages = engineState.spec.pages || [];
  const stories = engineState.spec.stories || [];
  const logicCases = engineState.spec.logic_cases || [];
  const apiRoutes = engineState.spec.api_routes || [];
  const driftDiags = (engineState.model_report?.diagnostics || []).filter((d) =>
    String(d.code || "").startsWith("VE_DRIFT_")
  );

  const browserCfg = getBrowserEngineConfig();
  const concretePageCount = pages.filter((p) => !p.route.includes("[...")).length;
  const browserPagesEst = browserCfg?.scope === "smoke" ? Math.min(10, concretePageCount) : concretePageCount;
  const browserStoriesEst = browserCfg?.include_stories !== false ? getLiveBrowserStories().length : 0;
  const browserSuiteEst = browserCfg?.enabled !== false ? browserPagesEst + browserStoriesEst : 0;

  const cov = engineState.coverage || null;
  if (elStCountCoverage) elStCountCoverage.textContent = cov ? `${cov.overall_percent}%` : "—";
  if (elStCountComponents) elStCountComponents.textContent = String(allComps.length);
  if (elStCountPages) elStCountPages.textContent = String(pages.length);
  if (elStCountStories) elStCountStories.textContent = String(stories.length);
  if (elStCountLogic) elStCountLogic.textContent = String(logicCases.length);
  if (elStCountApis) elStCountApis.textContent = String(apiRoutes.length);
  if (elStCountBrowser) {
    elStCountBrowser.textContent = String(
      engineState.browser_report ? engineState.browser_report.total_branches : (browserPagesEst + browserStoriesEst)
    );
  }
  if (elStCountHistory) {
    elStCountHistory.textContent = String(historyOverview?.total_runs || (historyOverview?.runs || []).length || 0);
  }

  for (const t of document.querySelectorAll(".status-subtab")) {
    const isAct = t.dataset.statusTab === activeStatusTab;
    t.classList.toggle("active", isAct);
    t.setAttribute("aria-selected", String(isAct));
  }
  for (const ch of document.querySelectorAll("[data-status-filter]")) {
    ch.classList.toggle("active", ch.dataset.statusFilter === activeStatusFilter);
  }
  if (elStatusStateChips) {
    elStatusStateChips.classList.toggle(
      "hidden",
      activeStatusTab === "coverage" || activeStatusTab === "history" || (activeStatusTab === "logic" && !engineState.logic_report)
    );
  }

  // Index verification results by story (real Chromium E2E stories first!) / component / logic case
  const storyResultById = new Map();
  for (const r of engineState.browser_report?.results || []) {
    if (String(r.scenario_id || "").startsWith("browser_story::")) {
      const sid = String(r.scenario_id).slice("browser_story::".length);
      storyResultById.set(sid, r);
    }
  }
  for (const r of engineState.story_report?.results || []) {
    if (!storyResultById.has(r.scenario_id)) {
      storyResultById.set(r.scenario_id, r);
    }
  }
  const uiResultsByComp = new Map();
  for (const r of engineState.driver_report?.results || []) {
    if (!uiResultsByComp.has(r.component)) uiResultsByComp.set(r.component, []);
    uiResultsByComp.get(r.component).push(r);
  }
  const logicResultByKey = new Map();
  for (const r of engineState.logic_report?.results || []) {
    logicResultByKey.set(r.scenario_id, r);
  }

  // KPI strip
  const reports = [
    engineState.logic_report,
    engineState.api_report,
    engineState.story_report,
    engineState.driver_report,
    engineState.browser_report,
  ].filter(Boolean);
  const hasRun = reports.length > 0;
  const totalPassed = reports.reduce((a, r) => a + (r.passed_branches || 0), 0);
  const apiReadyCount =
    (engineState.spec.http_contracts || []).reduce((acc, h) => acc + (h.cases?.length || 0), 0) +
    apiRoutes.length;
  const totalAll = hasRun
    ? reports.reduce((a, r) => a + (r.total_branches || 0), 0)
    : logicCases.length + (engineState.manifest.scenarios || []).length + apiReadyCount + browserSuiteEst;
  const totalFailed = reports.reduce((a, r) => a + (r.failed_branches || 0), 0);
  const allOk = hasRun && reports.every((r) => r.passed) && !driftDiags.some((d) => d.severity === "error");

  if (btnStatusRunFailed) {
    btnStatusRunFailed.textContent = totalFailed > 0 ? `▶ Nur Fehler (${totalFailed})` : "▶ Nur Fehler";
    btnStatusRunFailed.disabled = verificationRunning || totalFailed === 0;
  }

  if (elStatusSubtitle) {
    elStatusSubtitle.textContent = verificationRunning
      ? "Parallele Verifikation läuft non-blocking im Hintergrund — Ergebnisse streamen live…"
      : hasRun
        ? `${totalPassed}/${totalAll} Checks bestanden${lastVerifyElapsedSec !== null ? ` · Laufzeit ${lastVerifyElapsedSec.toFixed(1)}s` : ""} · ${allComps.length} Komp., ${pages.length} Pages, ${apiRoutes.length} APIs`
        : `${totalAll} Checks bereit · Klicke „Alles prüfen“ für den vollständigen Nachweis über Logik, APIs, UI & Chromium (inkl. E2E-Stories).`;
  }

  const logicKpi = engineState.logic_report
    ? { cls: engineState.logic_report.passed ? "pass" : "fail", val: `${engineState.logic_report.passed_branches}/${engineState.logic_report.total_branches}`, sub: engineState.logic_report.passed ? "Alle Regeln bestanden" : "Regel-Abweichungen" }
    : { cls: "", val: `${logicCases.length} bereit`, sub: "@case Domänenlogik" };
  const apiKpi = engineState.api_report
    ? {
        cls: engineState.api_report.passed && !driftDiags.some((d) => d.severity === "error") ? "pass" : "fail",
        val: `${engineState.api_report.passed_branches}/${engineState.api_report.total_branches}`,
        sub: driftDiags.length > 0 ? `${driftDiags.length} Drift-Hinweise` : `${apiRoutes.length} APIs · 0 Drift`,
      }
    : {
        cls: driftDiags.some((d) => d.severity === "error") ? "fail" : "",
        val: `${apiRoutes.length} Routen`,
        sub: driftDiags.length > 0 ? `${driftDiags.length} Drift-Hinweise` : "Real-Handler + Drift",
      };
  const browserStoryResults = (engineState.browser_report?.results || []).filter((r) =>
    String(r.scenario_id || "").startsWith("browser_story::")
  );
  const browserStoriesPassed = browserStoryResults.filter((r) => r.passed).length;
  const storyKpi = browserStoryResults.length > 0
    ? {
        cls: browserStoriesPassed === browserStoryResults.length ? "pass" : "fail",
        val: `${browserStoriesPassed}/${browserStoryResults.length}`,
        sub: browserStoriesPassed === browserStoryResults.length ? "Alle Chromium E2E-Stories grün" : "E2E-Story-Fehler erkannt",
      }
    : { cls: "", val: `${stories.length} bereit`, sub: "@story in Chromium (co-located)" };
  const uiKpi = engineState.driver_report
    ? { cls: engineState.driver_report.passed ? "pass" : "fail", val: `${engineState.driver_report.passed_branches}/${engineState.driver_report.total_branches}`, sub: engineState.driver_report.passed ? "Alle UI-Branches bestanden" : "UI-Defekt erkannt" }
    : { cls: "", val: `${(engineState.manifest.scenarios || []).length} bereit`, sub: "@ui.action Verträge" };
  const browserKpi = engineState.browser_report
    ? {
        cls: engineState.browser_report.passed ? "pass" : "fail",
        val: `${engineState.browser_report.passed_branches}/${engineState.browser_report.total_branches}`,
        sub: engineState.browser_report.passed ? "Chromium E2E grün" : "Browser-Fehler erkannt",
      }
    : {
        cls: "",
        val: browserCfg?.enabled !== false ? `${browserSuiteEst} bereit` : "Deaktiviert",
        sub: `Playwright Chromium · ${browserCfg?.mode === "headed" ? "Headed" : "Headless"}`,
      };
  const overallKpi = hasRun
    ? { cls: allOk ? "pass" : "fail", val: allOk ? `VERIFIED ✓` : `${totalPassed}/${totalAll}`, sub: allOk ? `${totalPassed}/${totalAll} Checks grün` : "Fehler im Bericht markiert" }
    : { cls: "", val: `${totalAll} BEREIT`, sub: "Noch kein Gesamtlauf" };

  if (elStatusKpis) {
    elStatusKpis.innerHTML = `
      <div class="kpi-card ${overallKpi.cls}"><span class="kpi-label">Gesamtstatus</span><span class="kpi-value">${escapeHtml(overallKpi.val)}</span><span class="kpi-sub">${escapeHtml(overallKpi.sub)}</span></div>
      <div class="kpi-card ${logicKpi.cls}"><span class="kpi-label">Business-Logik</span><span class="kpi-value">${escapeHtml(logicKpi.val)}</span><span class="kpi-sub">${escapeHtml(logicKpi.sub)}</span></div>
      <div class="kpi-card ${apiKpi.cls}"><span class="kpi-label">APIs &amp; Drift</span><span class="kpi-value">${escapeHtml(apiKpi.val)}</span><span class="kpi-sub">${escapeHtml(apiKpi.sub)}</span></div>
      <div class="kpi-card ${storyKpi.cls}"><span class="kpi-label">User Stories</span><span class="kpi-value">${escapeHtml(storyKpi.val)}</span><span class="kpi-sub">${escapeHtml(storyKpi.sub)}</span></div>
      <div class="kpi-card ${uiKpi.cls}"><span class="kpi-label">UI-Verträge</span><span class="kpi-value">${escapeHtml(uiKpi.val)}</span><span class="kpi-sub">${escapeHtml(uiKpi.sub)}</span></div>
      <div class="kpi-card ${browserKpi.cls}"><span class="kpi-label">Browser (Chromium)</span><span class="kpi-value">${escapeHtml(browserKpi.val)}</span><span class="kpi-sub">${escapeHtml(browserKpi.sub)}</span></div>
    `;
  }

  if (!statusViewOpen || !elStatusList) return;
  const q = (elStatusSearch?.value || "").trim().toLowerCase();
  elStatusList.innerHTML = "";

  const matchesStateFilter = (state) => {
    if (activeStatusFilter === "all") return true;
    if (activeStatusFilter === "verified") return state === "pass" || state === "ready";
    if (activeStatusFilter === "failed") return state === "fail";
    if (activeStatusFilter === "uncovered") return state === "uncovered";
    return true;
  };

  if (viewingHistoricalRun) {
    const banner = document.createElement("div");
    banner.className = "hist-viewing-banner";
    banner.style.marginBottom = "10px";
    banner.innerHTML = `
      <span><strong>Historischer Run #${viewingHistoricalRun.id}</strong> (${escapeHtml(formatHistoryDateTime(viewingHistoricalRun.created_at_ms))}) wird angezeigt — du siehst die gespeicherten Ergebnisse dieses Laufs.</span>
      <button type="button" class="btn btn-small" id="btn-exit-hist-view">← Zurück zum aktuellen Stand</button>
    `;
    elStatusList.appendChild(banner);
    banner.querySelector("#btn-exit-hist-view")?.addEventListener("click", exitHistoricalRunView);
  }

  if (activeStatusTab === "history") {
    const h = historyOverview || { db_path: "", gitignored: false, total_runs: 0, runs: [], regressions: [], fixed: [], flaky: [] };
    const shell = document.createElement("div");
    shell.className = "cov-shell";

    const shortDb = h.db_path ? h.db_path.replace(/^.*[/\\](\.(?:auon|ve)[/\\].*)$/, "$1") : ".auon/history.sqlite";
    const callouts = [];
    if ((h.regressions || []).length > 0) {
      callouts.push(`
        <div class="hist-callout regression">
          <span class="hist-callout-title">✗ ${h.regressions.length} Regression${h.regressions.length === 1 ? "" : "en"} seit dem vorigen Lauf</span>
          <ul>${h.regressions.slice(0, 8).map((r) => `<li><strong>${escapeHtml(r.label)}</strong> (${escapeHtml(r.engine)}): ${escapeHtml(r.prev_status)} → ${escapeHtml(r.curr_status)}</li>`).join("")}</ul>
        </div>
      `);
    }
    if ((h.fixed || []).length > 0) {
      callouts.push(`
        <div class="hist-callout fixed">
          <span class="hist-callout-title">✓ ${h.fixed.length} behobene Fehler seit dem vorigen Lauf</span>
          <ul>${h.fixed.slice(0, 8).map((r) => `<li><strong>${escapeHtml(r.label)}</strong> (${escapeHtml(r.engine)}): ${escapeHtml(r.prev_status)} → ${escapeHtml(r.curr_status)}</li>`).join("")}</ul>
        </div>
      `);
    }
    if ((h.flaky || []).length > 0) {
      callouts.push(`
        <div class="hist-callout flaky">
          <span class="hist-callout-title">⚠ ${h.flaky.length} instabile (Flaky) Checks in den letzten Läufen</span>
          <ul>${h.flaky.slice(0, 8).map((f) => `<li><strong>${escapeHtml(f.label)}</strong>: ${f.pass_count}× OK / ${f.fail_count}× FAIL (${f.sample_runs} Läufe)</li>`).join("")}</ul>
        </div>
      `);
    }

    const runsList = (h.runs || []).filter((r) => {
      if (!q) return true;
      return (
        String(r.id).includes(q) ||
        String(r.engine_filter || "").toLowerCase().includes(q) ||
        String(r.git_branch || "").toLowerCase().includes(q) ||
        String(r.git_commit || "").toLowerCase().includes(q)
      );
    });

    const rowsHtml = runsList.length
      ? runsList
          .map((r) => {
            const isViewing = viewingHistoricalRun?.id === r.id;
            const statusPill = !r.passed
              ? `<span class="pill pill-fail">FAIL · ${r.passed_checks}/${r.total_checks}</span>`
              : r.warning_checks > 0
                ? `<span class="pill pill-warn">✓ ${r.passed_checks}/${r.total_checks} · ⚠ ${r.warning_checks}</span>`
                : `<span class="pill pill-pass">PASS · ${r.passed_checks}/${r.total_checks}</span>`;
            const gitTag = r.git_branch || r.git_commit
              ? `${escapeHtml(r.git_branch || "")}${r.git_commit ? `@${escapeHtml(r.git_commit)}` : ""}`
              : "—";
            return `
              <tr class="${isViewing ? "hist-run-row-active" : ""}">
                <td class="cov-dom-name">#${r.id}</td>
                <td>${escapeHtml(formatHistoryDateTime(r.created_at_ms))}</td>
                <td><span class="micro-tag">${escapeHtml(r.engine_filter)}</span></td>
                <td>${gitTag}</td>
                <td>${statusPill}</td>
                <td>${r.coverage_percent !== null && r.coverage_percent !== undefined ? `${r.coverage_percent}%` : "—"}</td>
                <td>${((r.duration_ms || 0) / 1000).toFixed(1)}s</td>
                <td><button type="button" class="btn btn-small" data-load-run="${r.id}">${isViewing ? "Aktiv" : "Anzeigen →"}</button></td>
              </tr>
            `;
          })
          .join("")
      : `<tr><td colspan="8"><div class="empty-hint">Noch keine Läufe in SQLite gespeichert. Klicke oben auf <strong>▶ Alle Engines</strong> — ab sofort überleben alle Ergebnisse jeden Neustart.</div></td></tr>`;

    shell.innerHTML = `
      <div class="hist-meta-bar">
        <span class="api-fact-label">SQLite-Store:</span>
        <code class="mono-text">${escapeHtml(shortDb)}</code>
        <span class="micro-tag ${h.gitignored ? "verified" : "http-post"}">${h.gitignored ? "✓ per .auon/.gitignore ignoriert (nicht committen)" : "⚠ Bitte .auon/ in .gitignore eintragen"}</span>
        <span class="mono-muted">${h.total_runs || 0} gespeicherte Läufe (max. 50)</span>
        ${(h.total_runs || 0) > 0 ? `<button type="button" id="btn-hist-clear" class="btn btn-small btn-ghost" style="margin-left:auto;">Verlauf leeren</button>` : ""}
      </div>
      ${callouts.length > 0 ? `<div class="hist-callout-grid">${callouts.join("")}</div>` : ""}
      <div class="cov-section-card">
        <div class="cov-section-head">
          <h3>Gespeicherte Verifikationsläufe (${runsList.length})</h3>
          <span class="mono-muted">Letzter Stand wird beim Neustart automatisch geladen</span>
        </div>
        <div class="cov-table-wrap">
          <table class="cov-domain-table">
            <thead>
              <tr>
                <th>Run</th>
                <th>Zeitpunkt</th>
                <th>Engine</th>
                <th>Git</th>
                <th>Ergebnis</th>
                <th>Coverage</th>
                <th>Dauer</th>
                <th></th>
              </tr>
            </thead>
            <tbody>${rowsHtml}</tbody>
          </table>
        </div>
      </div>
    `;
    elStatusList.appendChild(shell);

    for (const btn of shell.querySelectorAll("[data-load-run]")) {
      btn.addEventListener("click", () => loadHistoricalRunIntoView(Number(btn.dataset.loadRun)));
    }
    shell.querySelector("#btn-hist-clear")?.addEventListener("click", async () => {
      await fetch("/api/history/clear", { method: "POST" });
      viewingHistoricalRun = null;
      await fetchHistoryOverview();
      renderStatusView();
    });
  } else if (activeStatusTab === "coverage") {
    if (!cov) {
      elStatusList.innerHTML = `<div class="empty-hint">Coverage-Bericht wird berechnet…</div>`;
      return;
    }

    const shell = document.createElement("div");
    shell.className = "cov-shell";

    const tier = covTier(cov.overall_percent);
    const gapsAll = cov.gaps || [];
    const filteredGaps = gapsAll.filter((g) => {
      if (activeCoverageGapFilter !== "all" && g.priority !== activeCoverageGapFilter) return false;
      if (!q) return true;
      return (
        String(g.title || "").toLowerCase().includes(q) ||
        String(g.domain || "").toLowerCase().includes(q) ||
        String(g.path || "").toLowerCase().includes(q) ||
        String(g.reason || "").toLowerCase().includes(q) ||
        String(g.category || "").toLowerCase().includes(q)
      );
    });

    const dimsHtml = (cov.dimensions || [])
      .map((d) => {
        const dt = covTier(d.percent);
        return `
          <div class="cov-dim-card">
            <div class="cov-dim-top">
              <span class="cov-dim-label">${escapeHtml(d.label)}</span>
              <span class="cov-dim-pct ${dt}">${d.percent}%</span>
            </div>
            <div class="cov-bar-track" aria-hidden="true">
              <div class="cov-bar-fill ${dt}" style="width:${d.percent}%"></div>
            </div>
            <div class="cov-dim-detail">${d.covered}/${d.total} abgedeckt · ${escapeHtml(d.detail)}</div>
          </div>
        `;
      })
      .join("");

    const domainsRowsHtml = (cov.domains || [])
      .map((row) => {
        const rt = covTier(row.overall_percent);
        return `
          <tr>
            <td class="cov-dom-name">${escapeHtml(row.domain)}</td>
            <td>${row.pages_covered}/${row.pages_total}</td>
            <td>${row.apis_covered}/${row.apis_total}</td>
            <td>${row.interactive_covered}/${row.interactive_total}</td>
            <td>${row.stories_count}</td>
            <td>
              <div class="cov-inline-bar">
                <div class="cov-bar-track"><div class="cov-bar-fill ${rt}" style="width:${row.overall_percent}%"></div></div>
                <span class="cov-dim-pct ${rt}" style="font-size:11px;min-width:34px;text-align:right;">${row.overall_percent}%</span>
              </div>
            </td>
          </tr>
        `;
      })
      .join("");

    const prioLabel = (p) => (p === "high" ? "Hoch" : p === "medium" ? "Mittel" : "Niedrig");
    const catLabel = (c) =>
      c === "api"
        ? "API"
        : c === "browser"
          ? "Chromium"
          : c === "story"
            ? "E2E Story"
            : c === "page"
              ? "Page"
              : c === "component"
                ? "Komponente"
                : c;
    const actionLabel = (k) =>
      k === "browser_page"
        ? "In Chromium öffnen →"
        : k === "api"
          ? "API-Inspector →"
          : k === "component"
            ? "In Sandbox öffnen →"
            : "Öffnen →";

    const gapsHtml =
      filteredGaps.length > 0
        ? filteredGaps
            .map(
              (g, idx) => `
                <div class="cov-gap-card ${escapeHtml(g.priority)}">
                  <div class="cov-gap-top">
                    <div class="cov-gap-id">
                      <span class="cov-prio-pill ${escapeHtml(g.priority)}">${prioLabel(g.priority)}</span>
                      <span class="micro-tag">${escapeHtml(catLabel(g.category))}</span>
                      <span class="micro-tag">${escapeHtml(g.domain)}</span>
                      <span class="cov-gap-title">${escapeHtml(g.title)}</span>
                    </div>
                    ${
                      g.action_kind && g.action_target
                        ? `<button type="button" class="btn btn-small" data-cov-gap-idx="${idx}">${escapeHtml(actionLabel(g.action_kind))}</button>`
                        : ""
                    }
                  </div>
                  <div class="cov-gap-path">${escapeHtml(g.path)}</div>
                  <div class="cov-gap-reason">${escapeHtml(g.reason)}</div>
                  <div class="cov-gap-rec">→ Empfehlung: ${escapeHtml(g.recommendation)}</div>
                </div>
              `
            )
            .join("")
        : `<div class="empty-hint">${
            gapsAll.length === 0
              ? "✓ Keine offenen Testlücken erkannt!"
              : "Keine Lücken für diesen Prioritäts-/Suchfilter."
          }</div>`;

    shell.innerHTML = `
      <div class="cov-hero">
        <div class="cov-hero-left">
          <div class="cov-hero-score ${tier}">${cov.overall_percent}%</div>
          <div class="cov-hero-copy">
            <span class="cov-hero-title">Gesamt-Abdeckung &amp; Lückenanalyse</span>
            <span class="cov-hero-sub">Kombiniert statische Verträge (@story, @http, @ui.action, @case) mit echten Laufzeit- &amp; Chromium-Prüfergebnissen.</span>
          </div>
        </div>
        <div class="cov-hero-badges">
          <span class="cov-prio-pill high">${cov.high_gap_count || 0} Hoch</span>
          <span class="cov-prio-pill medium">${cov.medium_gap_count || 0} Mittel</span>
          <span class="cov-prio-pill low">${cov.low_gap_count || 0} Niedrig</span>
          ${!hasRun ? `<button type="button" id="btn-cov-run-all" class="btn btn-primary btn-small">▶ Alle Engines für Live-Coverage prüfen</button>` : ""}
        </div>
      </div>

      <div class="cov-dim-grid">${dimsHtml}</div>

      <div class="cov-section-card">
        <div class="cov-section-head">
          <h3>Abdeckung nach Domain (schwächste zuerst)</h3>
          <span class="mono-muted">${(cov.domains || []).length} Domains</span>
        </div>
        <div class="cov-table-wrap">
          <table class="cov-domain-table">
            <thead>
              <tr>
                <th>Domain</th>
                <th>Pages</th>
                <th>APIs</th>
                <th>Interaktive Komp.</th>
                <th>@story</th>
                <th>Abdeckung</th>
              </tr>
            </thead>
            <tbody>${domainsRowsHtml}</tbody>
          </table>
        </div>
      </div>

      <div class="cov-section-card">
        <div class="cov-section-head">
          <h3>Fehlende Tests &amp; Abdeckungslücken (${filteredGaps.length}${filteredGaps.length !== gapsAll.length ? ` von ${gapsAll.length}` : ""})</h3>
          <div class="cov-prio-chips" role="group" aria-label="Prioritäts-Filter">
            <button type="button" class="subfilter-chip ${activeCoverageGapFilter === "all" ? "active" : ""}" data-cov-prio="all">Alle (${gapsAll.length})</button>
            <button type="button" class="subfilter-chip ${activeCoverageGapFilter === "high" ? "active" : ""}" data-cov-prio="high">Hoch (${cov.high_gap_count || 0})</button>
            <button type="button" class="subfilter-chip ${activeCoverageGapFilter === "medium" ? "active" : ""}" data-cov-prio="medium">Mittel (${cov.medium_gap_count || 0})</button>
            <button type="button" class="subfilter-chip ${activeCoverageGapFilter === "low" ? "active" : ""}" data-cov-prio="low">Niedrig (${cov.low_gap_count || 0})</button>
          </div>
        </div>
        <div class="cov-gap-list">${gapsHtml}</div>
      </div>
    `;

    elStatusList.appendChild(shell);

    shell.querySelector("#btn-cov-run-all")?.addEventListener("click", () => runVerification("all"));
    for (const chip of shell.querySelectorAll("[data-cov-prio]")) {
      chip.addEventListener("click", () => {
        activeCoverageGapFilter = chip.dataset.covPrio || "all";
        renderStatusView();
      });
    }
    for (const btn of shell.querySelectorAll("[data-cov-gap-idx]")) {
      btn.addEventListener("click", () => {
        const g = filteredGaps[Number(btn.dataset.covGapIdx)];
        if (g) openCoverageGapAction(g);
      });
    }
  } else if (activeStatusTab === "components") {
    const rows = allComps.map((c) => {
      const compStories = stories.filter(
        (st) =>
          st.target_kind === "component" &&
          st.target.toLowerCase() === c.name.toLowerCase() &&
          (!st.target_file || st.target_file.toLowerCase() === c.module_path.toLowerCase())
      );
      const uiRes = uiResultsByComp.get(c.name) || [];
      const storyRes = compStories.map((st) => storyResultById.get(st.id)).filter(Boolean);
      const allRes = [...uiRes, ...storyRes];
      const hasContract = (c.actions || []).length > 0 || compStories.length > 0;
      let state = "uncovered";
      if (allRes.length > 0) {
        state = allRes.every((r) => r.passed) ? "pass" : "fail";
      } else if (hasContract) {
        state = "ready";
      }
      const rank = state === "fail" ? 0 : state === "pass" ? 1 : state === "ready" ? 2 : 3;
      return { c, compStories, allRes, state, rank };
    });
    rows.sort((a, b) => a.rank - b.rank || a.c.name.localeCompare(b.c.name));

    const filtered = rows.filter(
      (row) =>
        matchesStateFilter(row.state) &&
        (!q || row.c.name.toLowerCase().includes(q) || row.c.module_path.toLowerCase().includes(q))
    );

    if (filtered.length === 0) {
      elStatusList.innerHTML = `<div class="empty-hint">Keine Komponenten für diesen Filter gefunden.</div>`;
      return;
    }

    for (const row of filtered) {
      const div = document.createElement("div");
      div.className = `status-row ${row.state}`;
      const pill =
        row.state === "pass"
          ? `<span class="pill pill-pass">PASS · ${row.allRes.length} Checks</span>`
          : row.state === "fail"
            ? `<span class="pill pill-fail">FAIL · ${row.allRes.filter((r) => !r.passed).length} Fehler</span>`
            : row.state === "ready"
              ? `<span class="pill pill-neutral">★ ${row.compStories.length} Stories · ${(row.c.actions || []).length} Verträge</span>`
              : `<span class="pill pill-neutral">○ Nur Sandbox</span>`;

      const checksHtml = row.allRes.length
        ? `<ul class="status-row-checks">${row.allRes
            .map((r) => `<li class="${r.passed ? "pass" : "fail"}">${r.passed ? "✓" : "✗"} <strong>${escapeHtml(r.component)}</strong> · ${escapeHtml(r.outcome)} (${r.duration_ms}ms)</li>`)
            .join("")}</ul>`
        : "";

      div.innerHTML = `
        <div class="status-row-main">
          <div class="status-row-id">
            <span class="status-row-name">&lt;${escapeHtml(row.c.name)} /&gt;</span>
            <span class="status-row-path">${escapeHtml(row.c.module_path)}</span>
          </div>
          <div class="status-row-right">
            ${pill}
            <button type="button" class="btn btn-small" data-open-comp="1">Öffnen →</button>
          </div>
        </div>
        ${checksHtml}
      `;
      div.querySelector("[data-open-comp]")?.addEventListener("click", () => {
        selectComponentEntry(row.c.name, row.c.module_path);
      });
      elStatusList.appendChild(div);
    }
  } else if (activeStatusTab === "pages") {
    const rows = pages.map((p) => {
      const pageStories = stories.filter(
        (st) =>
          st.target_kind === "page" &&
          (st.target.toLowerCase() === p.route.toLowerCase() ||
            (st.target_file && st.target_file.toLowerCase() === p.file_path.toLowerCase()))
      );
      const storyRes = pageStories.map((st) => storyResultById.get(st.id)).filter(Boolean);
      let state = "uncovered";
      if (storyRes.length > 0) state = storyRes.every((r) => r.passed) ? "pass" : "fail";
      else if (pageStories.length > 0) state = "ready";
      const rank = state === "fail" ? 0 : state === "pass" ? 1 : state === "ready" ? 2 : 3;
      return { p, pageStories, storyRes, state, rank };
    });
    rows.sort((a, b) => a.rank - b.rank || a.p.route.localeCompare(b.p.route));

    const filtered = rows.filter(
      (row) =>
        matchesStateFilter(row.state) &&
        (!q || row.p.route.toLowerCase().includes(q) || row.p.file_path.toLowerCase().includes(q))
    );

    if (filtered.length === 0) {
      elStatusList.innerHTML = `<div class="empty-hint">Keine Pages für diesen Filter gefunden.</div>`;
      return;
    }

    for (const row of filtered) {
      const div = document.createElement("div");
      div.className = `status-row ${row.state}`;
      const pill =
        row.state === "pass"
          ? `<span class="pill pill-pass">PASS · ${row.storyRes.length} Stories</span>`
          : row.state === "fail"
            ? `<span class="pill pill-fail">FAIL</span>`
            : row.state === "ready"
              ? `<span class="pill pill-neutral">★ ${row.pageStories.length} Stories bereit</span>`
              : `<span class="pill pill-neutral">○ Nur Sandbox</span>`;

      div.innerHTML = `
        <div class="status-row-main">
          <div class="status-row-id">
            <span class="status-row-name">${escapeHtml(row.p.route)}</span>
            <span class="status-row-path">${escapeHtml(row.p.file_path)}</span>
          </div>
          <div class="status-row-right">
            <span class="micro-tag ${row.p.is_async_rsc ? "rsc" : ""}">${row.p.is_async_rsc ? "RSC" : "Client"}</span>
            ${pill}
            <button type="button" class="btn btn-small" data-open-page="1">Öffnen →</button>
          </div>
        </div>
      `;
      div.querySelector("[data-open-page]")?.addEventListener("click", () => {
        handlePageClick(row.p);
      });
      elStatusList.appendChild(div);
    }
  } else if (activeStatusTab === "stories") {
    const rows = stories.map((st) => {
      const r = storyResultById.get(st.id);
      const state = r ? (r.passed ? "pass" : "fail") : "ready";
      const rank = state === "fail" ? 0 : state === "pass" ? 1 : 2;
      return { st, r, state, rank };
    });
    rows.sort((a, b) => a.rank - b.rank || a.st.title.localeCompare(b.st.title));
    const filtered = rows.filter(
      (row) =>
        matchesStateFilter(row.state) &&
        (!q ||
          row.st.title.toLowerCase().includes(q) ||
          row.st.feature.toLowerCase().includes(q) ||
          row.st.target.toLowerCase().includes(q))
    );

    if (filtered.length === 0) {
      elStatusList.innerHTML = `<div class="empty-hint">Keine User Stories für diesen Filter gefunden.</div>`;
      return;
    }

    for (const row of filtered) {
      const div = document.createElement("div");
      const traceData = (row.r?.trace || []).find((t) => t.kind === "browser_run")?.data || {};
      const isWarnRes = Boolean(row.r?.passed && (traceData.warning || String(row.r?.outcome || "").includes("⚠")));
      div.className = `status-row ${row.state}${isWarnRes ? " warn" : ""}`;
      const pill = row.r
        ? !row.r.passed
          ? `<span class="pill pill-fail">FAIL</span>`
          : isWarnRes
            ? `<span class="pill pill-warn">⚠ WARN · ${row.r.duration_ms}ms</span>`
            : `<span class="pill pill-pass">PASS · ${row.r.duration_ms}ms</span>`
        : `<span class="pill pill-neutral">${row.st.steps.length} Steps · Chromium bereit</span>`;

      const checksHtml = row.r
        ? `<ul class="status-row-checks">${(row.r.checks || [])
            .map((c) => renderCheckItemHtml(c))
            .join("")}</ul>`
        : `<div class="ro-muted" style="font-family:var(--font-mono);font-size:11px;margin-top:4px;">${(row.st.steps || []).map((s, idx) => `${idx + 1}. ${escapeHtml(formatStoryStepLabel(s))}`).join(" → ")}</div>`;

      const shotUrl = traceData.screenshot_url || (traceData.screenshot_file ? `/api/browser-screenshot/${encodeURIComponent(traceData.screenshot_file)}` : "");
      const shotFile = traceData.screenshot_file || (shotUrl ? shotUrl.split("/").pop() : "");
      const shotHtml = shotUrl
        ? `<details style="margin-top:8px;">
            <summary class="mono-muted" style="cursor:pointer;">📸 Screenshot anzeigen (${escapeHtml(shotFile)})</summary>
            <div class="browser-shot-frame" style="margin-top:8px;">
              <img class="browser-shot-thumb" src="${escapeHtml(shotUrl)}?t=${Date.now()}" alt="Chromium Screenshot ${escapeHtml(row.st.title)}" loading="lazy" />
            </div>
          </details>`
        : "";

      div.innerHTML = `
        <div class="status-row-main">
          <div class="status-row-id">
            <span class="status-row-name">▶ ${escapeHtml(row.st.title)}</span>
            <span class="status-row-path">${escapeHtml(row.st.feature)} · ${escapeHtml(row.st.target)} · ${escapeHtml(row.st.target_file || row.st.location?.file || "")}</span>
          </div>
          <div class="status-row-right">
            ${row.st.role ? `<span class="micro-tag">@as ${escapeHtml(row.st.role)}</span>` : ""}
            ${pill}
            <button type="button" class="btn btn-small btn-primary" data-play-story="1">▶ In Chromium öffnen</button>
          </div>
        </div>
        ${checksHtml}
        ${shotHtml}
      `;
      div.querySelector("[data-play-story]")?.addEventListener("click", () => {
        openBrowserStoryView(row.st);
      });
      elStatusList.appendChild(div);
    }
  } else if (activeStatusTab === "logic") {
    const rows = logicCases.map((lc) => {
      const id = `${lc.function_name}::${lc.case_name}`;
      const r = logicResultByKey.get(id);
      const state = r ? (r.passed ? "pass" : "fail") : "ready";
      const rank = state === "fail" ? 0 : state === "pass" ? 1 : 2;
      return { lc, r, state, rank };
    });
    rows.sort((a, b) => a.rank - b.rank || a.lc.file_path.localeCompare(b.lc.file_path) || a.lc.function_name.localeCompare(b.lc.function_name));
    const filtered = rows.filter(
      (row) =>
        matchesStateFilter(row.state) &&
        (!q ||
          row.lc.function_name.toLowerCase().includes(q) ||
          row.lc.case_name.toLowerCase().includes(q) ||
          row.lc.file_path.toLowerCase().includes(q))
    );

    if (filtered.length === 0) {
      elStatusList.innerHTML = `<div class="empty-hint">Keine Logik-Regeln für diesen Filter gefunden.</div>`;
      return;
    }

    for (const row of filtered) {
      const div = document.createElement("div");
      div.className = `status-row ${row.state}`;
      const pill = row.r
        ? row.r.passed
          ? `<span class="pill pill-pass">PASS · ${row.r.duration_ms}ms</span>`
          : `<span class="pill pill-fail">FAIL</span>`
        : `<span class="pill pill-neutral">@case bereit</span>`;
      const detail = row.r?.checks?.[0]?.detail || `${row.lc.function_name}(${row.lc.args_json.slice(1, -1)}) => ${row.lc.expected_json || row.lc.expected_throws || ""}`;
      div.innerHTML = `
        <div class="status-row-main">
          <div class="status-row-id">
            <span class="status-row-name">${escapeHtml(row.lc.function_name)} · ${escapeHtml(row.lc.case_name)}</span>
            <span class="status-row-path">${escapeHtml(row.lc.file_path)} — ${escapeHtml(detail)}</span>
          </div>
          <div class="status-row-right">${pill}</div>
        </div>
      `;
      elStatusList.appendChild(div);
    }
  } else if (activeStatusTab === "apis") {
    // Account coverage bar at top of APIs tab — never silently ignore configured accounts!
    const accBar = document.createElement("div");
    accBar.className = "api-live-auth-bar";
    accBar.style.marginBottom = "10px";
    const httpEng = getHttpEngineConfig();
    const accChips = (liveAuthStatus?.accounts || [])
      .filter((a) => a.enabled !== false)
      .map((a) => {
        if (a.auth === "none" || a.role === "guest") return `<span class="micro-tag">✓ ${escapeHtml(a.label)}</span>`;
        if (a.logged_in) return `<span class="micro-tag verified">✓ ${escapeHtml(a.label)} (Live-Session)</span>`;
        if (a.env_ready) return `<span class="micro-tag verified">✓ ${escapeHtml(a.label)} (.env bereit)</span>`;
        return `<span class="micro-tag http-post">⚠ ${escapeHtml(a.label)} (fehlt in .env: ${escapeHtml((a.missing_envs || []).join(", "))})</span>`;
      })
      .join("");
    accBar.innerHTML = `
      <span class="api-fact-label">HTTP/API-Engine:</span>
      <span class="micro-tag ${httpEng?.mode === "live_http" ? "verified" : ""}">${httpEng?.mode === "live_http" ? `Live HTTP (${escapeHtml(httpEng.base_url || apiLiveBaseUrl)})` : "In-Process (ohne DB)"}</span>
      <span class="api-fact-label">Aktive Accounts:</span>
      ${accChips}
      <button type="button" class="btn btn-small" id="btn-status-cfg-accounts" style="margin-left:auto;">🔌 Konfigurieren →</button>
    `;
    elStatusList.appendChild(accBar);
    accBar.querySelector("#btn-status-cfg-accounts")?.addEventListener("click", () => switchGlobalView("settings", { settingsTab: "auth" }));

    // Contract-Drift Banner at top of APIs tab
    const driftBox = document.createElement("div");
    if (driftDiags.length === 0) {
      driftBox.className = "drift-alert-box clean";
      driftBox.innerHTML = `<strong>✓ 0 Contract-Drift erkannt:</strong> Alle UI-<code>fetch()</code>-Aufrufe, <code>@effect</code>-Methoden, Statuscodes und Antwortfelder stimmen mit den realen <code>app/api/**/route.ts</code>-Handlern überein.`;
    } else {
      const hasErr = driftDiags.some((d) => d.severity === "error");
      driftBox.className = `drift-alert-box ${hasErr ? "error" : ""}`;
      driftBox.innerHTML = `<strong>${hasErr ? "✗" : "⚠"} ${driftDiags.length} Contract-Drift-Hinweise erkannt:</strong><ul class="status-row-checks">${driftDiags
        .map((d) => `<li class="${d.severity === "error" ? "fail" : ""}"><strong>${escapeHtml(d.code)}</strong>: ${escapeHtml(d.message)}</li>`)
        .join("")}</ul>`;
    }
    elStatusList.appendChild(driftBox);

    const apiResultsByFile = new Map();
    for (const r of engineState.api_report?.results || []) {
      const key = r.observed?.route || "";
      if (!apiResultsByFile.has(key)) apiResultsByFile.set(key, []);
      apiResultsByFile.get(key).push(r);
    }

    const rows = apiRoutes.map((route) => {
      const resList = apiResultsByFile.get(route.file_path) || [];
      const state =
        resList.length > 0
          ? resList.every((r) => r.passed)
            ? "pass"
            : "fail"
          : "ready";
      const rank = state === "fail" ? 0 : state === "pass" ? 1 : 2;
      return { route, resList, state, rank };
    });
    rows.sort((a, b) => a.rank - b.rank || a.route.route.localeCompare(b.route.route));

    const filtered = rows.filter(
      (row) =>
        matchesStateFilter(row.state) &&
        (!q ||
          row.route.route.toLowerCase().includes(q) ||
          row.route.file_path.toLowerCase().includes(q) ||
          (row.route.methods || []).join(" ").toLowerCase().includes(q))
    );

    if (filtered.length === 0) {
      elStatusList.innerHTML += `<div class="empty-hint">Keine API-Routen für diesen Filter gefunden.</div>`;
      return;
    }

    for (const row of filtered) {
      const div = document.createElement("div");
      div.className = `status-row ${row.state}`;
      const methodBadges = (row.route.methods || [])
        .map((m) => `<span class="micro-tag http-${m.toLowerCase()}">${escapeHtml(m)}</span>`)
        .join(" ");
      const authTag = row.route.requires_auth
        ? `<span class="micro-tag verified">🔒 Auth-Guard</span>`
        : `<span class="micro-tag">Public</span>`;
      const pill =
        row.state === "pass"
          ? `<span class="pill pill-pass">PASS · ${row.resList.length} Checks</span>`
          : row.state === "fail"
            ? `<span class="pill pill-fail">FAIL</span>`
            : `<span class="pill pill-neutral">Real-Handler bereit</span>`;

      const checksHtml = row.resList.length
        ? `<ul class="status-row-checks">${row.resList
            .map((r) => {
              const firstDetail = r.checks?.[0]?.detail || "";
              return `<li class="${r.passed ? "pass" : "fail"}">${r.passed ? "✓" : "✗"} <strong>${escapeHtml(r.component)}</strong> · ${escapeHtml(r.outcome)} (${r.duration_ms}ms) — ${escapeHtml(firstDetail)}${renderHttpExchangeHtml(r, false)}</li>`;
            })
            .join("")}</ul>`
        : "";

      div.innerHTML = `
        <div class="status-row-main">
          <div class="status-row-id">
            <span class="status-row-name">${escapeHtml(row.route.route)}</span>
            <span class="status-row-path">${escapeHtml(row.route.file_path)} · Status: ${(row.route.observed_statuses || []).join(", ") || "200"}</span>
          </div>
          <div class="status-row-right">
            ${methodBadges}
            ${authTag}
            ${pill}
            <button type="button" class="btn btn-small" data-open-api="1">Inspector →</button>
          </div>
        </div>
        ${checksHtml}
      `;
      div.querySelector("[data-open-api]")?.addEventListener("click", () => {
        openApiView(row.route);
      });
      elStatusList.appendChild(div);
    }
  } else if (activeStatusTab === "browser") {
    const bCfg = getBrowserEngineConfig();
    const bBar = document.createElement("div");
    bBar.className = "api-live-auth-bar";
    bBar.style.marginBottom = "10px";
    const accChips = (liveAuthStatus?.accounts || [])
      .filter((a) => a.enabled !== false)
      .map((a) => {
        if (a.auth === "none" || a.role === "guest") return `<span class="micro-tag">✓ ${escapeHtml(a.label)}</span>`;
        if (a.logged_in) return `<span class="micro-tag verified">✓ ${escapeHtml(a.label)} (Live-Session)</span>`;
        if (a.env_ready) return `<span class="micro-tag verified">✓ ${escapeHtml(a.label)} (.env bereit)</span>`;
        return `<span class="micro-tag http-post">⚠ ${escapeHtml(a.label)} (.env fehlt)</span>`;
      })
      .join("");
    bBar.innerHTML = `
      <span class="api-fact-label">Browser-Engine:</span>
      <span class="micro-tag verified">Playwright Chromium · ${bCfg?.mode === "headed" ? "Headed" : "Headless"}</span>
      <span class="micro-tag">${escapeHtml(bCfg?.base_url || apiLiveBaseUrl || "http://localhost:3000")}</span>
      <span class="api-fact-label">Accounts:</span>
      ${accChips}
      <button type="button" class="btn btn-small btn-primary" id="btn-status-run-browser-inline" style="margin-left:auto;">▶ Chromium-Suite starten</button>
      <button type="button" class="btn btn-small" id="btn-status-cfg-browser">🔌 Konfigurieren →</button>
    `;
    elStatusList.appendChild(bBar);
    bBar.querySelector("#btn-status-run-browser-inline")?.addEventListener("click", () => runVerification("browser-chromium"));
    bBar.querySelector("#btn-status-cfg-browser")?.addEventListener("click", () => switchGlobalView("settings", { settingsTab: "engines" }));

    const results = engineState.browser_report?.results || [];
    if (results.length > 0) {
      const sorted = [...results].sort((a, b) => {
        const rank = (x) => (!x.passed ? 0 : String(x.outcome || "").includes("⚠") ? 1 : 2);
        return rank(a) - rank(b) || String(a.component || "").localeCompare(String(b.component || ""));
      });
      const filtered = sorted.filter((r) => {
        const state = r.passed ? "pass" : "fail";
        if (!matchesStateFilter(state)) return false;
        if (!q) return true;
        return (
          String(r.component || "").toLowerCase().includes(q) ||
          String(r.outcome || "").toLowerCase().includes(q) ||
          String(r.observed?.route || "").toLowerCase().includes(q)
        );
      });
      if (filtered.length === 0) {
        elStatusList.innerHTML += `<div class="empty-hint">Keine Chromium-Ergebnisse für diesen Filter gefunden.</div>`;
        return;
      }
      for (const r of filtered) {
        const div = document.createElement("div");
        div.className = `status-row ${r.passed ? "pass" : "fail"}`;
        const traceData = (r.trace || []).find((t) => t.kind === "browser_run")?.data || {};
        const isWarnRes = Boolean(r.passed && (traceData.warning || String(r.outcome || "").includes("⚠")));
        const isStoryRes = traceData.kind === "story" || String(r.scenario_id || "").startsWith("browser_story::");
        const shotUrl = traceData.screenshot_url || (traceData.screenshot_file ? `/api/browser-screenshot/${encodeURIComponent(traceData.screenshot_file)}` : "");
        const shotFile = traceData.screenshot_file || (shotUrl ? shotUrl.split("/").pop() : "");
        const httpStatus = traceData.status || null;
        const finalUrl = traceData.final_url || r.observed?.navigation_events?.[0] || r.observed?.route || "";
        const storyMatch = isStoryRes
          ? getLiveBrowserStories().find((s) => s.id === traceData.story_id || `browser_story::${s.id}` === r.scenario_id)
          : null;
        const pageMatch = !isStoryRes
          ? pages.find(
              (p) =>
                p.file_path === r.observed?.route ||
                p.route === r.component ||
                materializeBrowserRouteForUi(p.route) === r.component
            )
          : null;
        if (isWarnRes) div.classList.add("warn");
        const pill = !r.passed
          ? `<span class="pill pill-fail">${escapeHtml(r.blame || "FAIL")}</span>`
          : isWarnRes
            ? `<span class="pill pill-warn">⚠ WARN · ${r.duration_ms}ms</span>`
            : `<span class="pill pill-pass">PASS · ${r.duration_ms}ms</span>`;
        const checksHtml = (r.checks || []).length
          ? `<ul class="status-row-checks">${r.checks.map((c) => renderCheckItemHtml(c)).join("")}</ul>`
          : "";
        const shotHtml = shotUrl
          ? `<details style="margin-top:8px;">
              <summary class="mono-muted" style="cursor:pointer;">📸 Screenshot anzeigen (${escapeHtml(shotFile)})</summary>
              <div class="browser-shot-frame" style="margin-top:8px;">
                <img class="browser-shot-thumb" src="${escapeHtml(shotUrl)}?t=${Date.now()}" alt="Chromium Screenshot ${escapeHtml(r.component)}" loading="lazy" />
              </div>
            </details>`
          : "";
        div.innerHTML = `
          <div class="status-row-main">
            <div class="status-row-id">
              <span class="status-row-name">${escapeHtml(r.component)} <span class="mono-muted">· ${escapeHtml(r.outcome)}</span></span>
              <span class="status-row-path">${escapeHtml(finalUrl)}${httpStatus ? ` · HTTP ${httpStatus}` : ""}</span>
            </div>
            <div class="status-row-right">
              ${isStoryRes ? `<span class="micro-tag verified">E2E Story</span>` : ""}
              ${httpStatus ? `<span class="micro-tag ${httpStatus < 400 ? "verified" : "http-post"}">HTTP ${httpStatus}</span>` : ""}
              ${pill}
              ${pageMatch || storyMatch ? `<button type="button" class="btn btn-small" data-open-browser-page="1">In Chromium →</button>` : ""}
            </div>
          </div>
          ${checksHtml}
          ${shotHtml}
        `;
        if (storyMatch) {
          div.querySelector("[data-open-browser-page]")?.addEventListener("click", () => openBrowserStoryView(storyMatch));
        } else if (pageMatch) {
          div.querySelector("[data-open-browser-page]")?.addEventListener("click", () => openBrowserView(pageMatch));
        }
        elStatusList.appendChild(div);
      }
    } else {
      const info = document.createElement("div");
      info.className = "drift-alert-box clean";
      info.innerHTML = `<strong>Playwright Chromium bereit:</strong> Klicke oben auf <strong>▶ Chromium-Suite starten</strong>, um die Kern-Routen (Public &amp; Auth mit konfigurierten Accounts) parallel in echtem Chromium zu prüfen — oder wähle links unter <strong>Chromium</strong> eine beliebige Page für einen sofortigen Live-Check mit Screenshot.`;
      elStatusList.appendChild(info);

      const filteredPages = pages.filter(
        (p) =>
          matchesStateFilter("ready") &&
          (!q || p.route.toLowerCase().includes(q) || p.file_path.toLowerCase().includes(q))
      );
      for (const p of filteredPages) {
        const div = document.createElement("div");
        div.className = "status-row ready";
        div.innerHTML = `
          <div class="status-row-main">
            <div class="status-row-id">
              <span class="status-row-name">${escapeHtml(p.route)}</span>
              <span class="status-row-path">${escapeHtml(p.file_path)}</span>
            </div>
            <div class="status-row-right">
              <span class="pill pill-neutral">Chromium bereit</span>
              <button type="button" class="btn btn-small" data-open-browser-page="1">In Chromium →</button>
            </div>
          </div>
        `;
        div.querySelector("[data-open-browser-page]")?.addEventListener("click", () => openBrowserView(p));
        elStatusList.appendChild(div);
      }
    }
  }
}

function applyVerifyJobProgress(job) {
  if (!job) return;
  const pct = job.total_checks > 0
    ? Math.max(4, Math.min(100, Math.round((job.done_checks / job.total_checks) * 100)))
    : 8;
  if (elStatusProgressFill) elStatusProgressFill.style.width = `${pct}%`;
  if (elStatusRunningTimer) {
    elStatusRunningTimer.textContent = `${((job.elapsed_ms || 0) / 1000).toFixed(1)}s`;
  }
  if (elStatusRunningTitle) {
    elStatusRunningTitle.textContent = `Parallele Projekt-Verifikation läuft… (${job.done_checks}/${job.total_checks} · ${pct}%)`;
  }
  const latest = (job.recent_events || []).at(-1);
  if (elStatusRunningDetail) {
    elStatusRunningDetail.textContent = latest
      ? `Zuletzt geprüft: ${latest.passed ? "✓" : "✗"} ${latest.label} (${latest.duration_ms}ms) — UI bleibt vollständig bedienbar`
      : `Prüfe parallel: Logik (@case), API-Handler (Real), UI-Verträge (@ui.action) & User Stories (@story)…`;
  }
  if (elStatusPhasePills && job.phases) {
    const phaseLabels = [
      ["logic", "Logik"],
      ["api", "APIs"],
      ["ui", "UI-Verträge"],
      ["stories", "Stories"],
      ["browser", "Chromium"],
    ];
    elStatusPhasePills.innerHTML = phaseLabels
      .map(([key, label]) => {
        const p = job.phases[key];
        if (!p) return "";
        const cls = p.failed > 0 ? "fail" : p.status === "done" ? "done" : "running";
        const icon = p.failed > 0 ? "✗" : p.status === "done" ? "✓" : "⟳";
        return `<span class="phase-pill ${cls}">${icon} ${label}: ${p.done}/${p.total}</span>`;
      })
      .join("");
  }

  // Merge live partial results into engineState so rows & KPIs update while running!
  if (engineState) {
    if (job.partial_logic_report) engineState.logic_report = job.partial_logic_report;
    if (job.partial_ui_report) engineState.driver_report = job.partial_ui_report;
    if (job.partial_api_results?.length > 0) {
      const passed = job.partial_api_results.filter((r) => r.passed).length;
      engineState.api_report = {
        driver: "api-route-driver",
        passed: passed === job.partial_api_results.length,
        total_branches: job.partial_api_results.length,
        passed_branches: passed,
        failed_branches: job.partial_api_results.length - passed,
        results: job.partial_api_results,
      };
    }
    if (job.partial_story_results?.length > 0) {
      const passed = job.partial_story_results.filter((r) => r.passed).length;
      engineState.story_report = {
        driver: "user-story-driver",
        passed: passed === job.partial_story_results.length,
        total_branches: job.partial_story_results.length,
        passed_branches: passed,
        failed_branches: job.partial_story_results.length - passed,
        results: job.partial_story_results,
      };
    }
    if (job.partial_browser_results?.length > 0) {
      const passed = job.partial_browser_results.filter((r) => r.passed).length;
      engineState.browser_report = {
        driver: "browser-chromium-driver",
        passed: passed === job.partial_browser_results.length,
        total_branches: job.partial_browser_results.length,
        passed_branches: passed,
        failed_branches: job.partial_browser_results.length - passed,
        results: job.partial_browser_results,
      };
    }
    renderHeaderAndDiagnostics();
    renderStatusView();
  }
}

function setVerifyUiBusy(busy) {
  verificationRunning = busy;
  if (elStatusRunningBar) elStatusRunningBar.classList.toggle("hidden", !busy);
  btnVerifyAll.disabled = busy;
  btnVerifyPanel.disabled = busy;
  if (btnStatusRun) btnStatusRun.disabled = busy;
  if (btnStatusRunFailed) btnStatusRunFailed.disabled = busy;
  if (btnStatusRunCore) btnStatusRunCore.disabled = busy;
  if (btnStatusRunApi) btnStatusRunApi.disabled = busy;
  if (btnStatusRunBrowser) btnStatusRunBrowser.disabled = busy;
  if (btnBrowserRunSuite) btnBrowserRunSuite.disabled = busy;
  btnVerifyAll.textContent = busy ? "Prüfe…" : "▶ Alles prüfen";
  elSyncDot.textContent = busy ? "PRÜFE…" : "BEREIT";
  elSyncDot.classList.toggle("paused", busy);
}

function stopVerifyPolling() {
  if (verifyPollHandle) {
    clearTimeout(verifyPollHandle);
    verifyPollHandle = null;
  }
  if (verifyTimerHandle) {
    clearInterval(verifyTimerHandle);
    verifyTimerHandle = null;
  }
}

async function pollVerificationStatus(reattachOnly = false) {
  try {
    const res = await fetch("/api/verify/status");
    if (!res.ok) return;
    const data = await res.json();
    const job = data.job;
    if (!job) return;

    if (job.running) {
      if (!verificationRunning) {
        setVerifyUiBusy(true);
      }
      applyVerifyJobProgress(job);
      verifyPollHandle = setTimeout(() => pollVerificationStatus(false), 250);
      return;
    }

    if (reattachOnly) {
      if (job.finished && data.state) {
        lastVerifyElapsedSec = (job.elapsed_ms || 0) / 1000;
        engineState = data.state;
        renderHeaderAndDiagnostics();
        renderVerifyResults();
        renderStatusView();
      }
      return;
    }

    // Finished!
    stopVerifyPolling();
    setVerifyUiBusy(false);
    lastVerifyElapsedSec = (job.elapsed_ms || 0) / 1000;
    if (job.error) {
      showStageBanner(`<strong>Verifikation fehlgeschlagen:</strong> ${escapeHtml(job.error)}`, true);
    } else if (data.state) {
      // Preserve currently mounted manifest/env if user navigated while verify ran!
      const prevManifest = engineState?.manifest;
      const prevEnv = engineState?.active_env;
      engineState = data.state;
      if (prevManifest && !statusViewOpen) {
        engineState.manifest = prevManifest;
        engineState.active_env = prevEnv;
      }
      viewingHistoricalRun = null;
      renderHeaderAndDiagnostics();
      renderVerifyResults();
      renderExplorer();
      renderStatusView();
      renderDocsView();
      fetchHistoryOverview().then(() => renderStatusView());
      refreshDiscoveredBrowserRoutes().then(() => {
        renderExplorer();
        renderBrowserView();
      });
      switchInspectorTab("oracles");
    }
  } catch (err) {
    if (!reattachOnly) {
      stopVerifyPolling();
      setVerifyUiBusy(false);
      showStageBanner(`<strong>Verifikation fehlgeschlagen:</strong> ${escapeHtml(err.message || String(err))}`, true);
    }
  }
}

async function fetchState() {
  const res = await fetch("/api/state");
  engineState = await res.json();
  if (engineState?.config) {
    projectConfig = structuredClone(engineState.config);
    const httpEng = getHttpEngineConfig();
    if (httpEng?.base_url) apiLiveBaseUrl = httpEng.base_url;
  }
  syncEnvDraftFromEngine();
  try {
    const authRes = await fetch("/api/live-auth/status");
    if (authRes.ok) liveAuthStatus = await authRes.json();
  } catch {}
  await refreshDiscoveredBrowserRoutes();
  await fetchHistoryOverview();
  await fetchWatchStatus(false);
  availableBrowserEngines = await fetchBrowserEngines();
  latestAgentLogs = await fetchLatestAgentLogs();
  updatePluginBadges();
  renderAll();
  const restored = await restoreStateFromPermalink();
  if (!restored) {
    syncPermalink("replace");
  }
  pollVerificationStatus(true);
}

window.addEventListener("popstate", () => {
  restoreStateFromPermalink();
});

async function runFailedOnlyVerification() {
  if (verificationRunning) return;
  openStatusView(activeStatusTab || "browser");
  setVerifyUiBusy(true);
  if (elStatusProgressFill) elStatusProgressFill.style.width = "6%";
  if (elStatusRunningTitle) {
    elStatusRunningTitle.textContent = "Prüfe gezielt nur fehlgeschlagene Checks…";
  }
  if (elStatusRunningDetail) {
    elStatusRunningDetail.textContent = "Nur defekte Engines, Routen & Stories werden erneut ausgeführt und zusammengeführt…";
  }
  if (elStatusRunningTimer) elStatusRunningTimer.textContent = "0.0s";
  if (elStatusPhasePills) elStatusPhasePills.innerHTML = "";

  try {
    const res = await fetch("/api/verify/start", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ mode: "failed" }),
    });
    const data = await res.json();
    if (!res.ok || data.error) {
      setVerifyUiBusy(false);
      showStageBanner(`<strong>Nur-Fehler-Prüfung fehlgeschlagen:</strong> ${escapeHtml(data.error || `HTTP ${res.status}`)}`, true);
      return;
    }
    if (data.noop) {
      setVerifyUiBusy(false);
      renderStatusView();
      showStageBanner(`<span><strong>✓</strong> ${escapeHtml(data.message || "Keine fehlgeschlagenen Checks vorhanden.")}</span>`);
      return;
    }
    if (data.job) applyVerifyJobProgress(data.job);
    verifyPollHandle = setTimeout(() => pollVerificationStatus(false), 200);
  } catch (err) {
    setVerifyUiBusy(false);
    showStageBanner(`<strong>Nur-Fehler-Prüfung fehlgeschlagen:</strong> ${escapeHtml(err.message || String(err))}`, true);
  }
}

function renderDocsView() {
  renderLivingDocsView({
    engineState,
    activeGlobalView,
    activeDocsDomain,
    setActiveDocsDomain: (d) => { activeDocsDomain = d; },
    elBadgeDocsCount,
    elDocsSubtitle,
    elDocsDomainChips,
    elDocsSearch,
    elDocsBody,
    switchGlobalView,
    runVerification,
    setBrowserSubTab,
    openBrowserStoryView,
    openApiView,
  });
}

async function runVerification(engineFilter = "all") {
  if (verificationRunning) return;
  const effEngine = typeof engineFilter === "string" ? engineFilter : "all";
  openStatusView(
    effEngine === "http-api"
      ? "apis"
      : effEngine === "browser"
        ? "browser"
        : activeStatusTab || "components"
  );
  setVerifyUiBusy(true);
  if (elStatusProgressFill) elStatusProgressFill.style.width = "4%";
  if (elStatusRunningTitle) {
    elStatusRunningTitle.textContent =
      effEngine === "http-api"
        ? "Starte HTTP / API Engine…"
        : effEngine === "browser"
          ? "Starte Browser Engine (Playwright)…"
          : effEngine === "auon-core"
            ? "Starte Auon Core…"
            : "Starte alle aktiven Engines parallel…";
  }
  if (elStatusRunningDetail) {
    elStatusRunningDetail.textContent =
      effEngine === "http-api"
        ? "Prüfe API-Routen & @http-Verträge mit allen konfigurierten Accounts…"
        : effEngine === "browser"
          ? "Öffne konfigurierte Playwright-Browser (Chromium/Firefox/WebKit) gegen die laufende App…"
          : effEngine === "auon-core"
            ? "Prüfe Spec, Logik (@case) & UI-Verträge (@ui.action)…"
            : "Prüfe alle aktiven Engine-Plugins parallel…";
  }
  if (elStatusRunningTimer) elStatusRunningTimer.textContent = "0.0s";
  if (elStatusPhasePills) elStatusPhasePills.innerHTML = "";
  renderStatusView();

  try {
    const res = await fetch("/api/verify/start", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ engine: effEngine }),
    });
    const data = await res.json();
    if (!res.ok || data.error) {
      setVerifyUiBusy(false);
      showStageBanner(`<strong>Verifikation fehlgeschlagen:</strong> ${escapeHtml(data.error || `HTTP ${res.status}`)}`, true);
      return;
    }
    if (data.job) applyVerifyJobProgress(data.job);
    verifyPollHandle = setTimeout(() => pollVerificationStatus(false), 200);
  } catch (err) {
    setVerifyUiBusy(false);
    showStageBanner(`<strong>Verifikation fehlgeschlagen:</strong> ${escapeHtml(err.message || String(err))}`, true);
  }
}

if (btnPlayStory) {
  btnPlayStory.addEventListener("click", () => {
    if (!activeStory) return;
    storyStepStates = {};
    renderStoryRunnerCard();
    sendSandbox({ cmd: "run_story", story: activeStory, stepDelayMs: 360 });
  });
}

/* ============================================================
   EVENT LISTENERS
   ============================================================ */
btnToggleExplorer.addEventListener("click", () => {
  const collapsed = elBenchLayout.classList.toggle("explorer-collapsed");
  btnToggleExplorer.setAttribute("aria-expanded", String(!collapsed));
});

if (btnToggleInspector) {
  btnToggleInspector.addEventListener("click", () => {
    const collapsed = elBenchLayout.classList.toggle("inspector-collapsed");
    btnToggleInspector.textContent = collapsed ? "⟨" : "⟩";
    btnToggleInspector.setAttribute("aria-expanded", String(!collapsed));
  });
}

if (btnMountHome) {
  btnMountHome.addEventListener("click", async () => {
    const pages = engineState?.spec?.pages || [];
    const homePage =
      pages.find((p) => p.route === "/[lang]" || p.route === "/") || pages[0];
    if (!homePage) return;
    setEngineTab("ve-core", false);
    setExplorerFilter("pages");
    await handlePageClick(homePage);
  });
}

if (btnMountVerified) {
  btnMountVerified.addEventListener("click", async () => {
    setEngineTab("ve-core", false);
    setExplorerFilter("components", "verified");
    await selectComponentEntry("", "");
  });
}

// Uniform Global View Switcher (Topbar center)
for (const tab of document.querySelectorAll(".global-nav-tab")) {
  tab.addEventListener("click", () => {
    switchGlobalView(tab.dataset.view);
  });
}

// Uniform Engine Plugin Switcher (Left Explorer Level 1)
for (const btn of document.querySelectorAll(".engine-switch-btn")) {
  btn.addEventListener("click", () => {
    setEngineTab(btn.dataset.engineTab, true);
  });
}

// VE Core Sub-Navigation (Left Explorer Level 2A)
for (const tab of document.querySelectorAll("#subnav-ve-core .subnav-tab")) {
  tab.addEventListener("click", () => {
    setExplorerFilter(tab.dataset.filter);
    renderExplorer();
  });
}

// Chromium Sub-Navigation (Left Explorer Level 2C: Pages | E2E-Stories)
for (const tab of document.querySelectorAll("#subnav-browser .subnav-tab")) {
  tab.addEventListener("click", () => {
    setBrowserSubTab(tab.dataset.browserTab || "pages");
    renderExplorer();
  });
}

// Settings Sub-Navigation (Engines / Auth / .env / Snapshot)
for (const btn of document.querySelectorAll(".settings-nav-item")) {
  btn.addEventListener("click", () => {
    switchSettingsTab(btn.dataset.settingsTab);
  });
}

if (btnExplorerApiSettings) {
  btnExplorerApiSettings.addEventListener("click", () => {
    switchGlobalView("settings", { settingsTab: "engines" });
  });
}
if (btnExplorerBrowserSettings) {
  btnExplorerBrowserSettings.addEventListener("click", () => {
    switchGlobalView("settings", { settingsTab: "engines" });
  });
}
if (btnBrowserRunSuite) {
  btnBrowserRunSuite.addEventListener("click", () => runVerification("browser-chromium"));
}
if (btnBrowserOpenStatus) {
  btnBrowserOpenStatus.addEventListener("click", () => switchGlobalView("status", { statusTab: "browser" }));
}
if (btnPropsOpenEnv) {
  btnPropsOpenEnv.addEventListener("click", () => {
    switchGlobalView("settings", { settingsTab: "env" });
  });
}
if (btnSettingsClose) {
  btnSettingsClose.addEventListener("click", () => switchGlobalView("workbench"));
}
if (btnPluginsSave) {
  btnPluginsSave.addEventListener("click", () => saveProjectConfig(false));
}
if (btnStatusOpenSettings) {
  btnStatusOpenSettings.addEventListener("click", () => switchGlobalView("settings", { settingsTab: "engines" }));
}
if (btnStatusRunCore) {
  btnStatusRunCore.addEventListener("click", () => runVerification("auon-core"));
}
if (btnStatusRunApi) {
  btnStatusRunApi.addEventListener("click", () => runVerification("http-api"));
}
if (btnStatusRunBrowser) {
  btnStatusRunBrowser.addEventListener("click", () => runVerification("browser"));
}
  if (btnStatusRun) {
  btnStatusRun.addEventListener("click", () => runVerification("all"));
}
if (btnStatusRunFailed) {
  btnStatusRunFailed.addEventListener("click", () => runFailedOnlyVerification());
}
if (btnDocsExportMd) {
  btnDocsExportMd.addEventListener("click", () => {
    window.location.href = "/api/docs/markdown?download=1";
  });
}
if (btnDocsExportHtml) {
  btnDocsExportHtml.addEventListener("click", () => {
    window.location.href = "/api/docs/html?download=1";
  });
}
if (elDocsSearch) {
  elDocsSearch.addEventListener("input", () => renderDocsView());
}
if (btnApiOpenStatus) {
  btnApiOpenStatus.addEventListener("click", () => switchGlobalView("status", { statusTab: "apis" }));
}
if (btnApiVerifyOne) {
  btnApiVerifyOne.addEventListener("click", async () => {
    if (!activeApiRoute) return;
    const targetApi = activeApiRoute;
    btnApiVerifyOne.disabled = true;
    btnApiVerifyOne.textContent = "Prüfe…";
    try {
      const res = await fetch("/api/verify-api-route", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ file_path: targetApi.file_path, route: targetApi.route }),
      });
      const data = await res.json();
      if (res.ok && data.api_report && engineState) {
        engineState.api_report = data.api_report;
        try {
          const covRes = await fetch("/api/coverage");
          if (covRes.ok) engineState.coverage = await covRes.json();
        } catch {}
        renderHeaderAndDiagnostics();
        renderVerifyResults();
        renderStatusView();
        renderApiView();
      } else if (data.error) {
        showStageBanner(`<strong>API-Prüfung fehlgeschlagen:</strong> ${escapeHtml(data.error)}`, true);
      }
    } catch (err) {
      showStageBanner(`<strong>API-Prüfung fehlgeschlagen:</strong> ${escapeHtml(err?.message || String(err))}`, true);
    } finally {
      btnApiVerifyOne.disabled = false;
      btnApiVerifyOne.textContent = "▶ Route prüfen";
    }
  });
}
for (const tab of document.querySelectorAll(".status-subtab")) {
  tab.addEventListener("click", () => {
    activeStatusTab = tab.dataset.statusTab;
    renderStatusView();
    if (activeGlobalView === "status") syncPermalink("push");
  });
}
for (const chip of document.querySelectorAll("[data-status-filter]")) {
  chip.addEventListener("click", () => {
    activeStatusFilter = chip.dataset.statusFilter;
    renderStatusView();
  });
}
if (elStatusSearch) {
  elStatusSearch.addEventListener("input", renderStatusView);
}

for (const chip of document.querySelectorAll("[data-comp-filter]")) {
  chip.addEventListener("click", () => {
    setExplorerFilter("components", chip.dataset.compFilter);
    renderExplorer();
  });
}

elExplorerSearch.addEventListener("input", renderExplorer);

for (const tab of document.querySelectorAll(".insp-tab")) {
  tab.addEventListener("click", () => switchInspectorTab(tab.dataset.tab));
}

elChkScopeActive.addEventListener("change", renderBranchController);

elLocaleSelect.addEventListener("change", () => {
  sendSandbox({ cmd: "set_locale", locale: elLocaleSelect.value });
});

elEnvSearch.addEventListener("input", renderEnvEditor);

btnEnvAdd.addEventListener("click", () => {
  const key = (elEnvNewKey.value || "").trim().toUpperCase().replace(/[^A-Z0-9_]/g, "_");
  const val = elEnvNewVal.value ?? "";
  if (!key) return;
  if (!customEnvKeys.includes(key)) customEnvKeys.push(key);
  envDraft[key] = val;
  envDirty = true;
  elEnvNewKey.value = "";
  elEnvNewVal.value = "";
  renderEnvEditor();
});

btnEnvReset.addEventListener("click", async () => {
  btnEnvReset.disabled = true;
  try {
    const res = await fetch("/api/env", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ reset: true }),
    });
    const data = await res.json();
    if (res.ok && !data.error) {
      customEnvKeys = [];
      engineState = data;
      syncEnvDraftFromEngine();
      iframe.src = `/sandbox/frame.html?t=${Date.now()}`;
      renderAll();
      showStageBanner("<span><strong>.env Variablen</strong> auf Projekt-Standardwerte zurückgesetzt.</span>");
    }
  } finally {
    btnEnvReset.disabled = false;
  }
});

btnEnvApply.addEventListener("click", async () => {
  btnEnvApply.disabled = true;
  btnEnvApply.textContent = "Baue neu…";
  try {
    // Only send non-empty or explicitly modified overrides
    const payloadEnv = {};
    for (const [k, v] of Object.entries(envDraft)) {
      if (v !== "") payloadEnv[k] = String(v);
    }
    const res = await fetch("/api/env", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ env: payloadEnv }),
    });
    const data = await res.json();
    if (!res.ok || data.error) {
      showStageBanner(`<strong>.env Rebuild fehlgeschlagen:</strong> ${escapeHtml(data.error || `HTTP ${res.status}`)}`, true);
      return;
    }
    engineState = data;
    syncEnvDraftFromEngine();
    iframe.src = `/sandbox/frame.html?t=${Date.now()}`;
    renderAll();
    showStageBanner("<span><strong>.env Variablen aktiv</strong> — Sandbox-Bundle deterministisch neu gebaut.</span>");
  } finally {
    btnEnvApply.textContent = "Anwenden & neu bauen";
    updateEnvIndicators();
  }
});

for (const chip of document.querySelectorAll("[data-trace-filter]")) {
  chip.addEventListener("click", () => {
    activeTraceFilter = chip.dataset.traceFilter;
    for (const c of document.querySelectorAll("[data-trace-filter]")) {
      c.classList.toggle("active", c === chip);
    }
    renderTrace();
  });
}

btnTraceExport.addEventListener("click", () => {
  const events = sandboxSnapshot?.trace || [];
  const lines = events.map((e) =>
    JSON.stringify({
      flow_id: e.flow_id || sandboxSnapshot?.flowId || "flow_interactive",
      timestamp_ms: e.atMs,
      kind: e.kind,
      name: e.data?.effectName || e.kind,
      message: e.message,
      payload: e.data || null,
    })
  );
  const blob = new Blob([lines.join("\n") + "\n"], { type: "application/x-ndjson" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `${engineState?.spec?.project_name || "ve"}-trace.jsonl`;
  a.click();
  URL.revokeObjectURL(url);
});

function matchConcreteRouteToPage(concretePath) {
  const clean = String(concretePath || "/").split("?")[0].replace(/\/+$/, "") || "/";
  const segs = clean.split("/").filter(Boolean);
  for (const p of engineState?.spec?.pages || []) {
    const pSegs = String(p.route || "/").split("/").filter(Boolean);
    if (pSegs.length !== segs.length) continue;
    let ok = true;
    for (let i = 0; i < pSegs.length; i++) {
      if (pSegs[i].startsWith("[") && pSegs[i].endsWith("]")) continue;
      if (pSegs[i] !== segs[i]) { ok = false; break; }
    }
    if (ok) return p;
  }
  return null;
}

window.addEventListener("message", (event) => {
  if (event.data?.source !== "ve-sandbox") return;
  if (event.data.type === "story_progress") {
    storyStepStates[event.data.stepIndex] = { status: event.data.status, detail: event.data.detail || "" };
    renderStoryRunnerCard();
    return;
  }
  if (event.data.type === "story_done") {
    showStageBanner(
      event.data.passed
        ? `<span><strong>✓ User Story bestanden:</strong> ${escapeHtml(activeStory?.title || event.data.storyId)}</span>`
        : `<span><strong>✗ User Story fehlgeschlagen:</strong> Prüfe die rot markierten Schritte rechts.</span>`,
      !event.data.passed
    );
    return;
  }
  if (event.data.type === "open_page_route") {
    const page = matchConcreteRouteToPage(event.data.route);
    if (page) {
      handlePageClick(page);
    } else {
      showStageBanner(`<span>Keine passende Next.js Page für Route <code>${escapeHtml(event.data.route)}</code> gefunden.</span>`);
    }
    return;
  }
  const prevRoute = sandboxSnapshot?.route;
  sandboxSnapshot = event.data.snapshot;
  renderRoutes();
  renderInterceptGate();
  renderTrace();
  if (prevRoute !== sandboxSnapshot?.route) {
    renderExplorer();
    renderBranchController();
    renderPropsEditor();
  }
});

btnModePause.addEventListener("click", () => {
  setMode("pause");
  renderBranchController();
});

btnModePreselect.addEventListener("click", () => {
  setMode("preselect");
  renderBranchController();
});

btnReset.addEventListener("click", () => {
  const entry = getActiveComponentEntry();
  sendSandbox({ cmd: "reset", route: entry?.route || engineState?.manifest?.default_route || "/" });
});

btnReanalyze.addEventListener("click", async () => {
  btnReanalyze.disabled = true;
  try {
    const res = await fetch("/api/reanalyze", { method: "POST" });
    const data = await res.json();
    if (res.ok && !data.error) {
      engineState = data;
      syncEnvDraftFromEngine();
      iframe.src = `/sandbox/frame.html?t=${Date.now()}`;
      renderAll();
    }
  } finally {
    btnReanalyze.disabled = false;
  }
});

btnSnapshot.addEventListener("click", async () => {
  btnSnapshot.disabled = true;
  try {
    const res = await fetch("/api/snapshot", { method: "POST" });
    const data = await res.json();
    if (res.ok && !data.error) {
      engineState = data;
      renderHeaderAndDiagnostics();
      showStageBanner("<strong>auon.snapshot.json</strong> aktualisiert und gesperrt.");
    }
  } finally {
    btnSnapshot.disabled = false;
  }
});

if (btnWatchToggle) {
  btnWatchToggle.addEventListener("click", () => toggleWatchMode());
}
btnVerifyAll.addEventListener("click", runVerification);
btnVerifyPanel.addEventListener("click", runVerification);

iframe.addEventListener("load", () => {
  if (!pendingNav) {
    hideStageLoader();
  }
  sendSandbox({ cmd: "set_mode", mode: currentMode });
  sendSandbox({ cmd: "request_state" });
  if (autoPlayStoryAfterLoad && activeStory) {
    autoPlayStoryAfterLoad = false;
    setTimeout(() => {
      sendSandbox({ cmd: "run_story", story: activeStory, stepDelayMs: 360 });
    }, 250);
  }
});

fetchState();
