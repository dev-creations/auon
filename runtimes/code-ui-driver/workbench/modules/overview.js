// @ts-check
import {
  esc,
  formatMs,
  formatTimestamp,
  classifyBrowserItem,
  extractBrowserResults,
  extractApiResults,
  extractUiResults,
  extractLogicResultError,
  computeVerificationDepth,
} from "./formatters.js";

/**
 * Computes calm, high-signal health summary stats across all active verification surfaces.
 * @param {any} state
 */
export function computeHealthSummary(state) {
  const spec = state?.spec || {};
  const pages = Array.isArray(spec.pages) ? spec.pages : [];
  const stories = Array.isArray(spec.stories) ? spec.stories : [];
  const apis = Array.isArray(spec.api_routes) ? spec.api_routes : [];
  const logic = Array.isArray(spec.logic_cases) ? spec.logic_cases : [];
  const components = Array.isArray(spec.ui_components) ? spec.ui_components : [];

  const { pages: browserPages, stories: browserStories } = extractBrowserResults(state);
  const apiResults = extractApiResults(state);
  const logicResults = Array.isArray(state?.logic_report?.results) ? state.logic_report.results : [];
  const uiChecks = extractUiResults(state);

  /** @type {Array<{ kind: "flows"|"pages"|"apis"|"logic"|"components", id: string, title: string, reason: string, severity: "fail"|"warn" }>} */
  const attention = [];

  // Pages
  let pagesPass = 0, pagesWarn = 0, pagesFail = 0;
  for (const r of browserPages) {
    const cls = classifyBrowserItem(r);
    if (cls === "fail") {
      pagesFail++;
      const bad = (r.checks || []).find((c) => !c.passed);
      attention.push({
        kind: "pages",
        id: r.route_pattern || r.route || "/",
        title: r.route || r.route_pattern || "/",
        reason: bad?.detail || bad?.label || bad?.name || r.error || "Page check failed",
        severity: "fail",
      });
    } else if (cls === "warn") {
      pagesWarn++;
      const w = (r.checks || []).find((c) => c.warning || String(c.label || c.name || "").toLowerCase().includes("warning"));
      attention.push({
        kind: "pages",
        id: r.route_pattern || r.route || "/",
        title: r.route || r.route_pattern || "/",
        reason: w?.detail || w?.label || w?.name || "Runtime warning",
        severity: "warn",
      });
    } else {
      pagesPass++;
    }
  }

  // User Flows (@story)
  let flowsPass = 0, flowsWarn = 0, flowsFail = 0;
  for (const r of browserStories) {
    const cls = classifyBrowserItem(r);
    if (cls === "fail") {
      flowsFail++;
      const bad = (r.checks || []).find((c) => !c.passed);
      attention.push({
        kind: "flows",
        id: r.id || r.story_id || "",
        title: r.title || r.id || "User Flow",
        reason: bad?.detail || bad?.label || bad?.name || r.error || "Flow step failed",
        severity: "fail",
      });
    } else if (cls === "warn") {
      flowsWarn++;
    } else {
      flowsPass++;
    }
  }

  // APIs
  let apisPass = 0, apisFail = 0;
  for (const r of apiResults) {
    if (r.passed === false || r.ok === false) {
      apisFail++;
      const compStr = String(r.component || "").trim();
      const routeOnly = compStr.includes(" ") ? compStr.split(/\s+/).slice(1).join(" ") : (r.route || compStr);
      const badCheck = Array.isArray(r.checks) ? r.checks.find((c) => c && c.passed === false) : null;
      attention.push({
        kind: "apis",
        id: routeOnly,
        title: compStr || `${r.method || "GET"} ${r.route || ""}`.trim(),
        reason: r.observed?.error_text || badCheck?.detail || badCheck?.name || r.error || r.message || r.outcome || "API check failed",
        severity: "fail",
      });
    } else {
      apisPass++;
    }
  }

  // Logic
  let logicPass = 0, logicFail = 0;
  for (const r of logicResults) {
    if (r.passed === false) {
      logicFail++;
      const fnName = r.component || r.function_name || "fn";
      const caseName = r.outcome || r.case_name || r.name || "";
      attention.push({
        kind: "logic",
        id: caseName || r.scenario_id || "",
        title: caseName ? `${fnName} · ${caseName}` : fnName,
        reason: extractLogicResultError(r) || "Unexpected return value",
        severity: "fail",
      });
    } else {
      logicPass++;
    }
  }

  // Components
  let compPass = 0, compFail = 0;
  for (const c of uiChecks) {
    if (c.passed === false) compFail++;
    else compPass++;
  }

  const totalPassed = pagesPass + flowsPass + apisPass + logicPass + compPass;
  const totalWarn = pagesWarn + flowsWarn;
  const totalFailed = pagesFail + flowsFail + apisFail + logicFail + compFail;
  const totalChecked = totalPassed + totalWarn + totalFailed;
  const totalDiscovered = pages.length + stories.length + apis.length + logic.length;

  return {
    pages: { total: pages.length, checked: browserPages.length, pass: pagesPass, warn: pagesWarn, fail: pagesFail },
    flows: { total: stories.length, checked: browserStories.length, pass: flowsPass, warn: flowsWarn, fail: flowsFail },
    apis: { total: apis.length, checked: apiResults.length, pass: apisPass, warn: 0, fail: apisFail },
    logic: { total: logic.length, checked: logicResults.length, pass: logicPass, warn: 0, fail: logicFail },
    components: { total: components.length, checked: uiChecks.length, pass: compPass, warn: 0, fail: compFail },
    totalPassed,
    totalWarn,
    totalFailed,
    totalChecked,
    totalDiscovered,
    attention,
  };
}

/**
 * Formats a human-readable phase string from `VerifyJobState`.
 * @param {any} job
 * @returns {string}
 */
function formatVerifyPhase(job) {
  const phase = String(job?.phase || "").trim();
  if (phase === "analyze") return "Analyzing project";
  if (job?.phases && typeof job.phases === "object") {
    const active = Object.entries(job.phases)
      .filter(([, p]) => p && Number(p.total || 0) > 0 && p.status === "running")
      .map(([name]) => name);
    if (active.length) return `Running ${active.join(", ")}`;
  }
  if (phase && phase !== "running" && phase !== "done" && phase !== "error") {
    return phase;
  }
  return "Running checks";
}

/**
 * Renders the clean Overview landing view.
 * @param {HTMLElement} root
 * @param {{
 *   state: any,
 *   verifyJob: any,
 *   historyRuns: any[],
 *   coverage: any,
 *   agentLogs: any,
 *   onNavigate: (view: string, id?: string) => void,
 *   onRunAll: () => void,
 *   onRunFailed: () => void,
 * }} ctx
 */
export function renderOverview(root, ctx) {
  const { state, verifyJob, historyRuns, coverage, agentLogs } = ctx;
  const h = computeHealthSummary(state);
  const depth = computeVerificationDepth(state);
  const running = Boolean(verifyJob?.running);
  const verifyError = !running && verifyJob?.error ? String(verifyJob.error) : null;
  const latestRun = historyRuns?.[0] || null;

  let verdictDot = "dot-idle";
  let verdictTitle = "Ready to verify your application";
  let verdictSub = `${h.totalDiscovered} checks discovered. Click Run Checks to verify your app.`;

  const waiting = Math.max(0, h.totalDiscovered - h.totalChecked);
  const doneChecks = Number(verifyJob?.done_checks || 0);
  const totalChecks = Number(verifyJob?.total_checks || 0);

  if (running) {
    verdictDot = "dot-warn";
    verdictTitle = "Verification in progress…";
    const phaseLabel = formatVerifyPhase(verifyJob);
    const countLabel = totalChecks > 0 ? `${doneChecks}/${totalChecks} checks` : "";
    verdictSub = [phaseLabel, countLabel, formatMs(verifyJob.elapsed_ms)].filter(Boolean).join(" · ");
  } else if (verifyError) {
    verdictDot = "dot-fail";
    verdictTitle = "Verification failed";
    verdictSub =
      h.totalChecked > 0
        ? `Last run aborted with an error · showing previous ${h.totalPassed}/${Math.max(h.totalDiscovered, h.totalChecked)} check results`
        : "The verification run failed before completing.";
  } else if (h.totalChecked > 0) {
    if (h.totalFailed > 0) {
      verdictDot = "dot-fail";
      verdictTitle = `${h.totalFailed} check${h.totalFailed === 1 ? " needs" : "s need"} attention`;
      verdictSub = `${h.totalPassed} passed · ${h.totalFailed} failed${h.totalWarn ? ` · ${h.totalWarn} warnings` : ""}${waiting ? ` · ${waiting} not run yet` : ""}`;
    } else if (h.totalWarn > 0) {
      verdictDot = "dot-warn";
      verdictTitle = "App healthy with minor warnings";
      verdictSub = `${h.totalPassed} passed · ${h.totalWarn} warning${h.totalWarn === 1 ? "" : "s"} · 0 failures${waiting ? ` · ${waiting} not run yet` : ""}`;
    } else if (waiting > 0) {
      verdictDot = "dot-pass";
      verdictTitle = `${h.totalPassed} of ${h.totalDiscovered} checks passing`;
      verdictSub = `${h.totalPassed} verified with zero errors · ${waiting} waiting (click Run Checks to verify all)`;
    } else {
      verdictDot = "dot-pass";
      verdictTitle = "All checks passing";
      verdictSub = `${h.totalPassed} of ${h.totalChecked} checks verified with zero errors`;
    }
    const lastTs = latestRun?.created_at_ms || latestRun?.timestamp_ms;
    if (lastTs) {
      verdictSub += ` · Last run ${formatTimestamp(lastTs)} (${formatMs(latestRun.duration_ms)})`;
    }
  }

  // Segmented pulse bar percentages
  const denom = Math.max(h.totalDiscovered, h.totalChecked, 1);
  const pctPass = h.totalChecked ? (h.totalPassed / denom) * 100 : 0;
  const pctWarn = h.totalChecked ? (h.totalWarn / denom) * 100 : 0;
  const pctFail = h.totalChecked ? (h.totalFailed / denom) * 100 : 0;
  const pctIdle = h.totalChecked ? (waiting / denom) * 100 : 100;

  const computedPct = totalChecks > 0 ? Math.round((doneChecks / totalChecks) * 100) : 12;
  const progressWidth = running ? Math.min(96, Math.max(8, computedPct)) : 0;

  const verifyErrorBannerHtml = verifyError
    ? `<div class="inline-alert inline-alert-fail" role="alert">
         <span class="status-dot dot-fail toast-dot" aria-hidden="true"></span>
         <div class="inline-alert-copy">
           <div class="inline-alert-title">Verification error</div>
           <div>${esc(verifyError)}</div>
         </div>
       </div>`
    : "";

  // Verification Depth card (Spec-verified vs Auto smoke only)
  const depthTotal = depth.specTotal + depth.autoSmokeTotal;
  const pctSpec = depthTotal > 0 ? (depth.specTotal / depthTotal) * 100 : 0;
  const pctSmoke = depthTotal > 0 ? (depth.autoSmokeTotal / depthTotal) * 100 : 0;
  const specPctRounded = depthTotal > 0 ? Math.round(pctSpec) : 0;

  /** @type {string[]} */
  const depthChips = [];
  if (depth.flowsSpec > 0) {
    depthChips.push(`<span class="depth-chip"><strong>Flows:</strong> ${depth.flowsSpec} spec</span>`);
  }
  if (h.pages.total > 0) {
    depthChips.push(
      `<span class="depth-chip"><strong>Pages:</strong> ${depth.pagesSpec} spec / ${depth.pagesSmoke} smoke</span>`
    );
  }
  if (h.apis.total > 0) {
    depthChips.push(
      `<span class="depth-chip"><strong>APIs:</strong> ${depth.apisSpec} spec / ${depth.apisSmoke} smoke</span>`
    );
  }
  if (depth.logicSpec > 0) {
    depthChips.push(`<span class="depth-chip"><strong>Logic:</strong> ${depth.logicSpec} spec</span>`);
  }
  if (depth.componentsSpec > 0) {
    depthChips.push(`<span class="depth-chip"><strong>Components:</strong> ${depth.componentsSpec} @ui.action</span>`);
  }

  const depthCardHtml = depthTotal > 0
    ? `<section class="depth-card" aria-label="Verification depth">
         <div class="depth-card-head">
           <div class="depth-card-title-row">
             <h2 class="depth-card-title">Verification Depth</h2>
             <span class="badge badge-spec">${depth.specTotal} Spec-verified</span>
             <span class="badge badge-smoke">${depth.autoSmokeTotal} Auto smoke only</span>
           </div>
           <span class="mono-sm muted">${specPctRounded}% explicit specs</span>
         </div>
         <div class="depth-bar" role="img" aria-label="${depth.specTotal} spec-verified checks and ${depth.autoSmokeTotal} auto smoke only checks">
           ${pctSpec > 0 ? `<div class="depth-seg-spec" style="width:${pctSpec.toFixed(1)}%"></div>` : ""}
           ${pctSmoke > 0 ? `<div class="depth-seg-smoke" style="width:${pctSmoke.toFixed(1)}%"></div>` : ""}
         </div>
         ${depthChips.length ? `<div class="depth-meta">${depthChips.join("")}</div>` : ""}
         <p class="depth-note">Auto smoke checks verify load, console errors, 5xx responses, and auth gates. Add <code>@story</code> or <code>@http</code> comments to verify business behavior.</p>
       </section>`
    : "";

  // Dynamic surface cards (only show what exists in this project!)
  /** @type {Array<{ view: string, label: string, count: number, checked: number, pass: number, fail: number, warn: number, depthLabel?: string, depthTone?: "spec"|"smoke" }>} */
  const surfaces = [];
  if (h.flows.total > 0) {
    surfaces.push({
      view: "flows",
      label: "User Flows",
      count: h.flows.total,
      ...h.flows,
      depthLabel: "Spec-verified · @story",
      depthTone: "spec",
    });
  }
  if (h.pages.total > 0) {
    const pagesDepthLabel =
      depth.pagesSpec === 0
        ? "All auto smoke"
        : depth.pagesSmoke === 0
          ? "All spec-verified"
          : `${depth.pagesSpec} spec · ${depth.pagesSmoke} smoke`;
    surfaces.push({
      view: "pages",
      label: "Pages",
      count: h.pages.total,
      ...h.pages,
      depthLabel: pagesDepthLabel,
      depthTone: depth.pagesSpec > 0 ? "spec" : "smoke",
    });
  }
  if (h.apis.total > 0) {
    const apisDepthLabel =
      depth.apisSpec === 0
        ? "All auto smoke"
        : depth.apisSmoke === 0
          ? "All spec-verified"
          : `${depth.apisSpec} spec · ${depth.apisSmoke} smoke`;
    surfaces.push({
      view: "apis",
      label: "APIs",
      count: h.apis.total,
      ...h.apis,
      depthLabel: apisDepthLabel,
      depthTone: depth.apisSpec > 0 ? "spec" : "smoke",
    });
  }
  if (h.logic.total > 0) {
    surfaces.push({
      view: "logic",
      label: "Logic",
      count: h.logic.total,
      ...h.logic,
      depthLabel: "Spec-verified · @case",
      depthTone: "spec",
    });
  }
  if (h.components.total > 0) {
    surfaces.push({
      view: "components",
      label: "Components",
      count: h.components.total,
      ...h.components,
      depthLabel: depth.componentsSpec > 0 ? `${depth.componentsSpec} @ui.action` : "Discovered",
      depthTone: depth.componentsSpec > 0 ? "spec" : "smoke",
    });
  }

  const surfaceCardsHtml = surfaces
    .map((s) => {
      const dot = s.fail > 0 ? "dot-fail" : s.warn > 0 ? "dot-warn" : s.checked > 0 ? "dot-pass" : "dot-idle";
      const totalSurface = Math.max(s.count, s.checked);
      const valText = s.checked > 0 ? `${s.pass}/${totalSurface}` : `${s.count}`;
      const subText =
        s.fail > 0
          ? `${s.fail} failed`
          : s.warn > 0
            ? `${s.warn} warning${s.warn === 1 ? "" : "s"}`
            : s.checked > 0 && s.checked < s.count
              ? `${s.pass} passed · ${s.count - s.checked} waiting`
              : s.checked > 0
                ? "All passing"
                : `${s.count} discovered`;
      const depthSubHtml = s.depthLabel
        ? `<div class="surface-card-depth ${s.depthTone === "spec" ? "is-spec" : "is-smoke"}">${esc(s.depthLabel)}</div>`
        : "";
      return `
        <button type="button" class="surface-card" data-nav-view="${esc(s.view)}">
          <div class="surface-card-head">
            <span>${esc(s.label)}</span>
            <span class="status-dot ${dot}" aria-hidden="true"></span>
          </div>
          <div class="surface-card-value">${esc(valText)}</div>
          <div class="surface-card-sub">${esc(subText)}</div>
          ${depthSubHtml}
        </button>`;
    })
    .join("");

  // Needs Attention section (failures first, then warnings — max 12 shown cleanly)
  const sortedAttention = [...h.attention].sort((a, b) => (a.severity === b.severity ? 0 : a.severity === "fail" ? -1 : 1));
  const attentionHtml = sortedAttention.length
    ? `
      <div class="card">
        <div class="card-head">
          <h2 class="card-title">Needs Attention (${sortedAttention.length})</h2>
          ${h.totalFailed > 0 ? `<button type="button" class="btn btn-sm btn-danger-soft" id="ov-rerun-failed">Re-run Failed</button>` : ""}
        </div>
        <div class="check-list">
          ${sortedAttention
            .slice(0, 12)
            .map(
              (item) => `
              <div class="check-row">
                <div class="check-row-main">
                  <span class="status-dot ${item.severity === "fail" ? "dot-fail" : "dot-warn"}" style="margin-top:6px"></span>
                  <div class="check-row-copy">
                    <div class="check-row-title">${esc(item.title)}</div>
                    <div class="check-row-detail">${esc(item.reason)}</div>
                  </div>
                </div>
                <div class="check-row-actions">
                  <button type="button" class="btn btn-sm btn-quiet" data-inspect-kind="${esc(item.kind)}" data-inspect-id="${esc(item.id)}">Inspect →</button>
                </div>
              </div>`
            )
            .join("")}
        </div>
      </div>`
    : "";

  // Quiet AI log note (so humans know deep triage is automatically available to AI agents)
  const logPath = agentLogs?.failures_md_path || ".yanluo/logs/failures.md";
  const aiLogHtml =
    h.totalFailed > 0 || agentLogs?.failures_md
      ? `<div class="ai-log-note">
           <span>Machine-readable failure report for AI agents written to <code class="mono-sm">${esc(logPath)}</code></span>
           <button type="button" class="btn btn-sm btn-quiet" data-nav-view="settings">Configure logs →</button>
         </div>`
      : "";

  // Recent Runs (compact 5-row table)
  const recentRuns = Array.isArray(historyRuns) ? historyRuns.slice(0, 5) : [];
  const runsHtml = recentRuns.length
    ? `
      <div class="card">
        <div class="card-head">
          <h2 class="card-title">Recent Runs</h2>
          <span class="mono-sm muted">SQLite history</span>
        </div>
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr><th>When</th><th>Result</th><th>Checks</th><th>Duration</th><th>Scope</th></tr>
            </thead>
            <tbody>
              ${recentRuns
                .map((run) => {
                  const failedCnt = Number(run.failed_checks ?? run.failed ?? 0);
                  const passedCnt = Number(run.passed_checks ?? (typeof run.passed === "number" ? run.passed : 0));
                  const totalCnt = Number(run.total_checks ?? run.total ?? passedCnt + failedCnt);
                  const ok = failedCnt === 0 && run.passed !== false;
                  const ts = run.created_at_ms || run.timestamp_ms;
                  return `
                    <tr>
                      <td>${esc(formatTimestamp(ts))}</td>
                      <td><span class="badge ${ok ? "badge-pass" : "badge-fail"}">${ok ? "Passed" : `${failedCnt} failed`}</span></td>
                      <td class="mono-sm">${esc(passedCnt)}/${esc(totalCnt)}</td>
                      <td class="mono-sm muted">${esc(formatMs(run.duration_ms))}</td>
                      <td class="muted-sm">${esc(run.engine_filter || run.trigger || "all")}</td>
                    </tr>`;
                })
                .join("")}
            </tbody>
          </table>
        </div>
      </div>`
    : "";

  // Coverage Gaps (collapsed disclosure by default!)
  const gaps = Array.isArray(coverage?.gaps) ? coverage.gaps : [];
  const coverageHtml = gaps.length
    ? `
      <details class="tech-details" data-details-key="coverage-gaps">
        <summary>Coverage &amp; Suggested Tests (${gaps.length} gap${gaps.length === 1 ? "" : "s"})</summary>
        <div class="tech-details-body" style="padding:0">
          <div class="check-list">
            ${gaps
              .slice(0, 15)
              .map(
                (g) => `
                <div class="check-row">
                  <div class="check-row-copy">
                    <div class="check-row-title">${esc(g.target || g.title || g.category)}</div>
                    <div class="check-row-detail">${esc(g.reason || g.suggestion || "")}</div>
                  </div>
                  <span class="badge">${esc(g.category || "gap")}</span>
                </div>`
              )
              .join("")}
          </div>
        </div>
      </details>`
    : "";

  root.innerHTML = `
    ${verifyErrorBannerHtml}
    <section class="pulse-card" aria-label="Application health">
      ${running ? `<div class="pulse-progress-line" style="width:${progressWidth}%"></div>` : ""}
      <div class="pulse-top">
        <div>
          <div class="pulse-verdict">
            <span class="pulse-verdict-dot ${verdictDot}" aria-hidden="true"></span>
            <h1 class="pulse-title">${esc(verdictTitle)}</h1>
          </div>
          <p class="pulse-meta">${esc(verdictSub)}</p>
        </div>
        <div class="header-actions">
          ${h.totalFailed > 0 && !running ? `<button type="button" class="btn btn-danger-soft" id="pulse-run-failed">Re-run Failed</button>` : ""}
          <button type="button" class="btn btn-primary" id="pulse-run-all" ${running ? "disabled" : ""}>
            ${running ? `<span class="spinner" aria-hidden="true"></span> Running…` : `▶ Run Checks`}
          </button>
        </div>
      </div>

      <div class="pulse-bar" role="img" aria-label="Verification status distribution">
        ${pctPass > 0 ? `<div class="pulse-seg pass" style="width:${pctPass.toFixed(1)}%"></div>` : ""}
        ${pctWarn > 0 ? `<div class="pulse-seg warn" style="width:${pctWarn.toFixed(1)}%"></div>` : ""}
        ${pctFail > 0 ? `<div class="pulse-seg fail" style="width:${pctFail.toFixed(1)}%"></div>` : ""}
        ${pctIdle > 0 ? `<div class="pulse-seg idle" style="width:${pctIdle.toFixed(1)}%"></div>` : ""}
      </div>

      <div class="pulse-legend">
        <div class="pulse-legend-items">
          <span class="legend-item"><span class="status-dot dot-pass"></span> ${h.totalPassed} passed</span>
          ${h.totalWarn ? `<span class="legend-item"><span class="status-dot dot-warn"></span> ${h.totalWarn} warnings</span>` : ""}
          ${h.totalFailed ? `<span class="legend-item"><span class="status-dot dot-fail"></span> ${h.totalFailed} failed</span>` : ""}
          ${waiting > 0 ? `<span class="legend-item"><span class="status-dot dot-idle"></span> ${waiting} waiting</span>` : ""}
        </div>
        <span class="mono-sm muted">${esc(state?.spec?.runtime?.name || "Auto")}</span>
      </div>
    </section>

    ${depthCardHtml}
    ${surfaces.length ? `<div class="surface-grid">${surfaceCardsHtml}</div>` : ""}
    ${attentionHtml}
    ${aiLogHtml}
    ${runsHtml}
    ${coverageHtml}
  `;

  root.querySelector("#pulse-run-all")?.addEventListener("click", ctx.onRunAll);
  root.querySelector("#pulse-run-failed")?.addEventListener("click", ctx.onRunFailed);
  root.querySelector("#ov-rerun-failed")?.addEventListener("click", ctx.onRunFailed);
  root.querySelectorAll("[data-nav-view]").forEach((el) => {
    el.addEventListener("click", () => {
      const v = el.getAttribute("data-nav-view");
      if (v) ctx.onNavigate(v);
    });
  });
  root.querySelectorAll("[data-inspect-kind]").forEach((el) => {
    el.addEventListener("click", () => {
      const kind = el.getAttribute("data-inspect-kind") || "overview";
      const id = el.getAttribute("data-inspect-id") || "";
      ctx.onNavigate(kind, id);
    });
  });
}
