// @ts-check
import {
  esc,
  formatMs,
  formatStepHuman,
  classifyBrowserItem,
  resolveRoutePath,
  isParameterizedRoute,
  formatLogicExpected,
  extractLogicResultError,
  extractTraceInfo,
} from "./formatters.js";

/**
 * Renders a Playwright `.zip` trace download & `show-trace` command callout when available.
 * @param {any} result
 * @param {{ compact?: boolean }} [opts]
 * @returns {string}
 */
export function renderTraceCallout(result, opts = {}) {
  const { traceFile, traceUrl } = extractTraceInfo(result);
  if (!traceUrl || !traceFile) return "";
  const showCmd = `npx playwright show-trace ${traceFile}`;
  const cls = opts.compact ? "trace-callout trace-callout-compact" : "trace-callout";
  return `
    <div class="${cls}">
      <div class="trace-callout-copy">
        <div class="trace-callout-title">
          <span>Playwright Trace</span>
          <span class="mono-sm muted">${esc(traceFile)}</span>
        </div>
        <code class="mono-sm trace-cmd">${esc(showCmd)}</code>
      </div>
      <div class="trace-callout-actions">
        <button type="button" class="btn btn-sm btn-quiet" data-copy-trace="${esc(showCmd)}">Copy command</button>
        <a class="btn btn-sm" href="${esc(traceUrl)}" download="${esc(traceFile)}">Download Playwright Trace (.zip)</a>
      </div>
    </div>`;
}

/**
 * Attaches copy-to-clipboard listeners for `[data-copy-trace]` buttons inside `root`.
 * @param {HTMLElement} root
 */
function wireTraceCopyButtons(root) {
  root.querySelectorAll("[data-copy-trace]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const cmd = btn.getAttribute("data-copy-trace") || "";
      if (!cmd) return;
      let copied = false;
      try {
        if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
          await navigator.clipboard.writeText(cmd);
          copied = true;
        }
      } catch {
        copied = false;
      }
      if (!copied) {
        try {
          const ta = document.createElement("textarea");
          ta.value = cmd;
          ta.setAttribute("readonly", "");
          ta.style.position = "fixed";
          ta.style.opacity = "0";
          document.body.appendChild(ta);
          ta.select();
          copied = document.execCommand("copy");
          ta.remove();
        } catch {
          copied = false;
        }
      }
      if (copied) {
        const orig = btn.textContent || "Copy command";
        btn.textContent = "Copied";
        window.setTimeout(() => {
          btn.textContent = orig;
        }, 1800);
      }
    });
  });
}

/**
 * Renders a persistent inline error callout box.
 * @param {string} title
 * @param {string} message
 */
function renderInlineErrorCallout(title, message) {
  return `
    <div class="inline-alert inline-alert-fail" role="alert">
      <span class="status-dot dot-fail toast-dot" aria-hidden="true"></span>
      <div class="inline-alert-copy">
        <div class="inline-alert-title">${esc(title)}</div>
        <div>${esc(message)}</div>
      </div>
    </div>`;
}

/**
 * Renders the compact browser/account toolbar controls (only when >1 option exists).
 * @param {{ accounts: any[], selectedAccount: string, browsers: any[], selectedBrowser: string, showBrowser: boolean }} opts
 */
function renderCompactSelectors(opts) {
  const parts = [];
  if (opts.accounts.length > 1) {
    const options = opts.accounts
      .map(
        (a) =>
          `<option value="${esc(a.id)}" ${a.id === opts.selectedAccount ? "selected" : ""}>${esc(a.label || a.id)}</option>`
      )
      .join("");
    parts.push(`<select id="detail-account" class="select-compact" aria-label="Test account">${options}</select>`);
  }
  const availableBrowsers = opts.browsers.filter((b) => b.available);
  if (opts.showBrowser && availableBrowsers.length > 1) {
    const options = availableBrowsers
      .map(
        (b) =>
          `<option value="${esc(b.id)}" ${b.id === opts.selectedBrowser ? "selected" : ""}>${esc(b.name)}</option>`
      )
      .join("");
    parts.push(`<select id="detail-browser" class="select-compact" aria-label="Browser">${options}</select>`);
  }
  return parts.join("");
}

/**
 * Renders the Obsidian Browser Preview Stage (live frame or final screenshot).
 * @param {string | null} imageUrl
 * @param {string} urlLabel
 * @param {string} statusLabel
 * @param {boolean} running
 */
function renderPreviewStage(imageUrl, urlLabel, statusLabel, running) {
  const safeImageUrl =
    typeof imageUrl === "string" && imageUrl.startsWith("/api/browser-screenshot/")
      ? imageUrl
      : null;
  return `
    <div class="preview-stage">
      <div class="preview-stage-bar">
        <span id="preview-stage-url">${esc(urlLabel)}</span>
        <span id="preview-stage-status">${running ? esc(statusLabel || "Live preview…") : esc(statusLabel)}</span>
      </div>
      <div id="preview-stage-body" class="preview-stage-body">
        ${
          safeImageUrl
            ? `<img class="preview-img" src="${esc(safeImageUrl)}" alt="Browser preview of ${esc(urlLabel)}" />`
            : `<div class="preview-empty">${running ? "Waiting for browser frame…" : "Click Run to launch a real browser check and capture a live preview."}</div>`
        }
      </div>
    </div>`;
}

/**
 * Smoothly updates live browser job preview frame & logs in place without destroying
 * open `<details>`, text selection, or input focus during polling.
 * Returns true if updated in place, or false if caller should do a full render.
 * @param {HTMLElement} root
 * @param {string} key
 * @param {any} liveJob
 * @returns {boolean}
 */
export function updateBrowserLiveProgress(root, key, liveJob) {
  if (!liveJob?.running) return false;
  if (root.dataset.liveJobKey !== key) return false;
  const runBtn = /** @type {HTMLButtonElement | null} */ (
    root.querySelector("#btn-run-flow, #btn-run-page")
  );
  if (!runBtn || !runBtn.disabled) return false;

  const urlEl = root.querySelector("#preview-stage-url");
  if (urlEl && liveJob.url) {
    urlEl.textContent = String(liveJob.url);
  }
  const statusEl = root.querySelector("#preview-stage-status");
  if (statusEl) {
    const phase = liveJob.phase || "Live preview…";
    statusEl.textContent = liveJob.elapsed_ms ? `${phase} · ${formatMs(liveJob.elapsed_ms)}` : phase;
  }

  const frameUrl =
    typeof liveJob.live_frame_url === "string" && liveJob.live_frame_url.startsWith("/api/browser-screenshot/")
      ? `${liveJob.live_frame_url}${liveJob.live_frame_url.includes("?") ? "&" : "?"}seq=${liveJob.frame_seq || 0}`
      : null;
  const bodyEl = root.querySelector("#preview-stage-body");
  if (bodyEl && frameUrl) {
    let img = /** @type {HTMLImageElement | null} */ (bodyEl.querySelector("img.preview-img"));
    if (!img) {
      bodyEl.innerHTML = `<img class="preview-img" src="${esc(frameUrl)}" alt="Live browser preview" />`;
    } else if (img.getAttribute("src") !== frameUrl) {
      img.setAttribute("src", frameUrl);
    }
  }

  const netLogs = Array.isArray(liveJob.network_requests) ? liveJob.network_requests : [];
  const consoleLogs = Array.isArray(liveJob.console_logs) ? liveJob.console_logs : [];
  const netEl = root.querySelector("#tech-net-logs");
  if (netEl && netLogs.length) {
    netEl.textContent = netLogs
      .slice(0, 50)
      .map((r) => `${r.status || "…"} ${r.method || "GET"} ${r.url || ""}`)
      .join("\n");
    netEl.classList.remove("hidden");
    root.querySelector("#tech-net-empty")?.classList.add("hidden");
  }
  const consoleEl = root.querySelector("#tech-console-logs");
  if (consoleEl && consoleLogs.length) {
    consoleEl.textContent = consoleLogs
      .slice(0, 25)
      .map((l) => `[${l.type || "log"}] ${l.text || ""}`)
      .join("\n");
    consoleEl.classList.remove("hidden");
  }
  const summaryEl = root.querySelector("#tech-details-summary");
  if (summaryEl && key.startsWith("page:")) {
    summaryEl.textContent = `Technical Details (Source, Network${netLogs.length ? ` · ${netLogs.length}` : ""})`;
  }
  return true;
}

/**
 * Renders a single User Flow (`@story`) cleanly with the signature Step Ledger + Auto-Cleanup.
 * @param {HTMLElement} root
 * @param {{
 *   story: any,
 *   lastResult: any,
 *   liveJob: any,
 *   accounts: any[],
 *   selectedAccount: string,
 *   browsers: any[],
 *   selectedBrowser: string,
 *   baseUrl: string,
 *   routeOverride?: string,
 *   onRouteOverrideChange?: (storyId: string, routeOverride: string) => void,
 *   onAccountChange: (id: string) => void,
 *   onBrowserChange: (id: string) => void,
 *   onRunFlow: (story: any, routeOverride?: string) => void,
 * }} ctx
 */
export function renderFlowDetail(root, ctx) {
  const { story, lastResult, liveJob } = ctx;
  if (!story) {
    delete root.dataset.liveJobKey;
    root.innerHTML = `<div class="empty-state"><h3>No user flows yet</h3><p>Add co-located <code>@story</code> JSDoc blocks to pages to verify end-to-end user journeys in a real browser.</p></div>`;
    return;
  }

  root.dataset.liveJobKey = `story:${story.id}`;
  const running = Boolean(liveJob?.running);
  const jobError = !running && liveJob?.error ? String(liveJob.error) : null;
  const result = liveJob?.result || lastResult || null;
  const cls = jobError ? "fail" : result ? classifyBrowserItem(result) : "idle";
  const statusBadge = running
    ? `<span class="badge badge-warn">Running…</span>`
    : jobError
      ? `<span class="badge badge-fail">Error</span>`
      : cls === "pass"
        ? `<span class="badge badge-pass">Passed</span>`
        : cls === "fail"
          ? `<span class="badge badge-fail">Failed</span>`
          : cls === "warn"
            ? `<span class="badge badge-warn">Warning</span>`
            : `<span class="badge">Not run</span>`;

  const steps = Array.isArray(story.steps) ? story.steps : [];
  const cleanupSteps = Array.isArray(story.cleanup)
    ? story.cleanup
    : Array.isArray(story.cleanup_steps)
      ? story.cleanup_steps
      : [];
  const resultChecks = Array.isArray(result?.checks) ? result.checks : [];

  const stepRowsHtml = steps
    .map((step, idx) => {
      const check = resultChecks.find((c) => String(c.label || c.name || "").startsWith(`${idx + 1}.`));
      const rowCls = check ? (check.passed ? "step-pass" : "step-fail") : "";
      const marker = check ? (check.passed ? "✓" : "✗") : String(idx + 1);
      return `
        <li class="step-row ${rowCls}">
          <span class="step-num">${esc(marker)}</span>
          <div class="step-copy">
            <div class="step-title">${esc(formatStepHuman(step))}</div>
            ${check && !check.passed && check.detail ? `<div class="step-error">${esc(check.detail)}</div>` : ""}
          </div>
        </li>`;
    })
    .join("");

  const formatCleanup = (c) => {
    if (!c) return "";
    if (c.kind === "api") {
      const exp = c.expected_status ? ` → ${c.expected_status}` : "";
      return `${c.method || "DELETE"} ${c.path || "/"}${exp}`;
    }
    if ((c.kind === "ui" || c.kind === "step") && c.step) return formatStepHuman(c.step);
    return formatStepHuman(c);
  };

  const cleanupHtml = cleanupSteps.length
    ? `<div class="step-cleanup-banner">
         <span>Automatic cleanup (${cleanupSteps.length} step${cleanupSteps.length === 1 ? "" : "s"}) · runs in <code>try / finally</code></span>
         <span class="mono-sm">${esc(cleanupSteps.map(formatCleanup).join(" → "))}</span>
       </div>`
    : "";

  const frameUrl = liveJob?.live_frame_url
    ? `${liveJob.live_frame_url}${liveJob.live_frame_url.includes("?") ? "&" : "?"}seq=${liveJob.frame_seq || 0}`
    : result?.screenshot_url || (result?.screenshot ? `/api/browser-screenshot/${encodeURIComponent(result.screenshot)}` : null);

  const isParamTarget = isParameterizedRoute(story.target || "");
  const routeOverride = typeof ctx.routeOverride === "string" ? ctx.routeOverride : "";
  const routeLabel = running && liveJob?.url
    ? String(liveJob.url)
    : `${ctx.baseUrl}${routeOverride.trim() || result?.final_url?.replace(/^https?:\/\/[^/]+/, "") || story.target || "/"}`;
  const durationLabel = running
    ? (liveJob?.phase ? `${liveJob.phase}${liveJob.elapsed_ms ? ` · ${formatMs(liveJob.elapsed_ms)}` : ""}` : "Live preview…")
    : result?.duration_ms
      ? formatMs(result.duration_ms)
      : "Ready";
  const netLogs = liveJob?.network_requests || result?.network_requests || [];
  const consoleLogs = liveJob?.console_logs || result?.console_logs || [];

  const errorBannerHtml = jobError
    ? renderInlineErrorCallout("Browser check failed", jobError)
    : !running && result?.passed === false && result?.error && !resultChecks.some((c) => !c.passed && c.detail)
      ? renderInlineErrorCallout("Flow check failed", String(result.error))
      : "";

  const traceSource = extractTraceInfo(result).traceUrl ? result : liveJob;
  const failedTraceHtml = !running && cls === "fail" ? renderTraceCallout(traceSource) : "";
  const techTraceHtml = renderTraceCallout(traceSource, { compact: true });

  const routeOverrideHtml = isParamTarget
    ? `<div class="route-override-bar">
         <label for="flow-route-override">Route override</label>
         <input
           id="flow-route-override"
           class="text-input mono-sm"
           type="text"
           value="${esc(routeOverride)}"
           placeholder="Auto-resolve via route_params / discovered routes"
         />
       </div>`
    : "";

  root.innerHTML = `
    <div class="view-header">
      <div>
        <div class="eyebrow">
          <span>${esc(story.feature || "User Flow")}</span>
          <span>·</span>
          <span>Role: ${esc(story.role || "guest")}</span>
          <span class="badge badge-spec">Spec-verified · @story</span>
          ${statusBadge}
        </div>
        <h1 class="page-title">${esc(story.title)}</h1>
      </div>
      <div class="header-actions">
        ${renderCompactSelectors({ ...ctx, showBrowser: true })}
        <button type="button" class="btn btn-primary" id="btn-run-flow" ${running ? "disabled" : ""}>
          ${running ? `<span class="spinner"></span> Running…` : `▶ Run Flow`}
        </button>
      </div>
    </div>

    ${errorBannerHtml}
    ${failedTraceHtml}

    <div class="card">
      <div class="card-head">
        <h2 class="card-title">Steps (${steps.length})</h2>
        <span class="mono-sm muted">${esc(story.target || "/")}</span>
      </div>
      ${routeOverrideHtml}
      <ol class="step-ledger">${stepRowsHtml}</ol>
      ${cleanupHtml}
    </div>

    ${renderPreviewStage(frameUrl, routeLabel, durationLabel, running)}

    <details class="tech-details" data-details-key="flow-tech">
      <summary id="tech-details-summary">Technical Details (Checks, Network, Source)</summary>
      <div class="tech-details-body">
        ${techTraceHtml}
        <div class="muted-sm" style="margin-bottom:10px">Source: <code class="mono-sm">${esc(story.location?.file || "—")}:${esc(story.location?.line || 1)}</code></div>
        ${
          resultChecks.length
            ? `<div class="check-list" style="margin-bottom:12px;border:1px solid var(--border);border-radius:var(--radius-sm)">
                 ${resultChecks
                   .map(
                     (c) => `<div class="check-row">
                       <div class="check-row-main">
                         <span class="status-dot ${c.passed ? (c.warning ? "dot-warn" : "dot-pass") : "dot-fail"}" style="margin-top:6px"></span>
                         <div class="check-row-copy">
                           <div class="check-row-title">${esc(c.label || c.name || "Check")}</div>
                           ${c.detail ? `<div class="check-row-detail">${esc(c.detail)}</div>` : ""}
                         </div>
                       </div>
                     </div>`
                   )
                   .join("")}
               </div>`
            : ""
        }
        <pre id="tech-net-logs" class="code-block ${netLogs.length ? "" : "hidden"}">${esc(netLogs.slice(0, 40).map((r) => `${r.status || "…"} ${r.method || "GET"} ${r.url || ""}`).join("\n"))}</pre>
        <p id="tech-net-empty" class="muted-sm ${netLogs.length ? "hidden" : ""}">No network trace captured yet.</p>
        <pre id="tech-console-logs" class="code-block ${consoleLogs.length ? "" : "hidden"}" style="margin-top:10px">${esc(consoleLogs.slice(0, 25).map((l) => `[${l.type || "log"}] ${l.text || ""}`).join("\n"))}</pre>
      </div>
    </details>
  `;

  const routeOverrideEl = /** @type {HTMLInputElement | null} */ (root.querySelector("#flow-route-override"));
  if (routeOverrideEl) {
    routeOverrideEl.addEventListener("input", () => {
      ctx.onRouteOverrideChange?.(story.id, routeOverrideEl.value);
    });
  }
  root.querySelector("#btn-run-flow")?.addEventListener("click", () => {
    const ov = routeOverrideEl ? routeOverrideEl.value : routeOverride;
    ctx.onRunFlow(story, ov);
  });
  root.querySelector("#detail-account")?.addEventListener("change", (e) => {
    ctx.onAccountChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
  root.querySelector("#detail-browser")?.addEventListener("change", (e) => {
    ctx.onBrowserChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
  wireTraceCopyButtons(root);
}

/**
 * Renders a single Page check view cleanly.
 * @param {HTMLElement} root
 * @param {{
 *   page: any,
 *   lastResult: any,
 *   liveJob: any,
 *   matchedStories?: any[],
 *   onOpenStory?: (storyId: string) => void,
 *   accounts: any[],
 *   selectedAccount: string,
 *   browsers: any[],
 *   selectedBrowser: string,
 *   baseUrl: string,
 *   routeParams: Record<string, string>,
 *   onAccountChange: (id: string) => void,
 *   onBrowserChange: (id: string) => void,
 *   onRunPage: (page: any, resolvedPath: string) => void,
 * }} ctx
 */
export function renderPageDetail(root, ctx) {
  const { page, lastResult, liveJob } = ctx;
  if (!page) {
    delete root.dataset.liveJobKey;
    root.innerHTML = `<div class="empty-state"><h3>No pages discovered</h3><p>Pages from your framework router will appear here automatically.</p></div>`;
    return;
  }

  root.dataset.liveJobKey = `page:${page.route}`;
  const running = Boolean(liveJob?.running);
  const jobError = !running && liveJob?.error ? String(liveJob.error) : null;
  const result = liveJob?.result || lastResult || null;
  const cls = jobError ? "fail" : result ? classifyBrowserItem(result) : "idle";
  const resolved = resolveRoutePath(page.route, ctx.routeParams);
  const matchedStories = Array.isArray(ctx.matchedStories) ? ctx.matchedStories : [];

  const depthBadge =
    matchedStories.length > 0
      ? `<span class="badge badge-spec">Spec-verified · ${matchedStories.length} @story</span>`
      : `<span class="badge badge-smoke">Auto smoke</span>`;

  const coverageBannerHtml =
    matchedStories.length > 0
      ? `<div class="linked-stories-row">
           <span class="linked-stories-label">Covered by @story:</span>
           ${matchedStories
             .map(
               (st) =>
                 `<button type="button" class="linked-story-pill" data-open-story="${esc(st.id)}">${esc(st.title || st.id)} <span aria-hidden="true">→</span></button>`
             )
             .join("")}
         </div>`
      : `<div class="coverage-hint">
           <span>Automatic smoke checks verify page load, console errors, 5xx responses, and auth gates. Add a <code>@story</code> comment to verify interactions and business behavior.</span>
         </div>`;

  const statusBadge = running
    ? `<span class="badge badge-warn">Checking…</span>`
    : jobError
      ? `<span class="badge badge-fail">Error</span>`
      : cls === "pass"
        ? `<span class="badge badge-pass">Healthy</span>`
        : cls === "fail"
          ? `<span class="badge badge-fail">Issue found</span>`
          : cls === "warn"
            ? `<span class="badge badge-warn">Warning</span>`
            : `<span class="badge">Not checked</span>`;

  const checks = Array.isArray(result?.checks) ? result.checks : [];
  const checksHtml = checks.length
    ? `<div class="card">
           <div class="card-head">
             <h2 class="card-title">Health Checks</h2>
             <span class="mono-sm muted">${(result?.http_status ?? result?.status) ? `HTTP ${esc(result?.http_status ?? result?.status)}` : ""} ${result?.duration_ms ? `· ${formatMs(result.duration_ms)}` : ""}</span>
           </div>
           <div class="check-list">
             ${checks
               .map((c) => {
                 const dot = !c.passed ? "dot-fail" : c.warning ? "dot-warn" : "dot-pass";
                 return `
                   <div class="check-row">
                     <div class="check-row-main">
                       <span class="status-dot ${dot}" style="margin-top:6px"></span>
                       <div class="check-row-copy">
                         <div class="check-row-title">${esc(c.label || c.name || "Check")}</div>
                         ${c.detail ? `<div class="check-row-detail">${esc(c.detail)}</div>` : ""}
                       </div>
                     </div>
                   </div>`;
               })
               .join("")}
           </div>
       </div>`
    : "";

  const frameUrl = liveJob?.live_frame_url
    ? `${liveJob.live_frame_url}${liveJob.live_frame_url.includes("?") ? "&" : "?"}seq=${liveJob.frame_seq || 0}`
    : result?.screenshot_url || (result?.screenshot ? `/api/browser-screenshot/${encodeURIComponent(result.screenshot)}` : null);

  const netLogs = liveJob?.network_requests || result?.network_requests || [];
  const consoleLogs = liveJob?.console_logs || result?.console_logs || [];
  const stageStatus = running
    ? (liveJob?.phase ? `${liveJob.phase}${liveJob.elapsed_ms ? ` · ${formatMs(liveJob.elapsed_ms)}` : ""}` : "Live preview…")
    : result?.duration_ms
      ? formatMs(result.duration_ms)
      : "Ready";

  const errorBannerHtml = jobError
    ? renderInlineErrorCallout("Browser check failed", jobError)
    : !running && result?.passed === false && result?.error && !checks.some((c) => !c.passed && c.detail)
      ? renderInlineErrorCallout("Page check failed", String(result.error))
      : "";

  const traceSource = extractTraceInfo(result).traceUrl ? result : liveJob;
  const failedTraceHtml = !running && cls === "fail" ? renderTraceCallout(traceSource) : "";
  const techTraceHtml = renderTraceCallout(traceSource, { compact: true });

  root.innerHTML = `
    <div class="view-header">
      <div>
        <div class="eyebrow">
          <span>Page Check</span>
          ${depthBadge}
          ${statusBadge}
        </div>
        <h1 class="page-title page-title-mono">${esc(page.route)}</h1>
        ${resolved !== page.route ? `<p class="page-sub mono-sm">Resolved URL: ${esc(ctx.baseUrl)}${esc(resolved)}</p>` : ""}
      </div>
      <div class="header-actions">
        ${renderCompactSelectors({ ...ctx, showBrowser: true })}
        <button type="button" class="btn btn-primary" id="btn-run-page" ${running ? "disabled" : ""}>
          ${running ? `<span class="spinner"></span> Running…` : `▶ Run Page`}
        </button>
      </div>
    </div>

    ${coverageBannerHtml}
    ${errorBannerHtml}
    ${failedTraceHtml}
    ${checksHtml}
    ${renderPreviewStage(frameUrl, running && liveJob?.url ? String(liveJob.url) : `${ctx.baseUrl}${resolved}`, stageStatus, running)}

    <details class="tech-details" data-details-key="page-tech">
      <summary id="tech-details-summary">Technical Details (Source, Network${netLogs.length ? ` · ${netLogs.length}` : ""})</summary>
      <div class="tech-details-body">
        ${techTraceHtml}
        <div class="muted-sm" style="margin-bottom:10px">File: <code class="mono-sm">${esc(page.file_path || "—")}</code></div>
        <pre id="tech-net-logs" class="code-block ${netLogs.length ? "" : "hidden"}">${esc(netLogs.slice(0, 50).map((r) => `${r.status || "…"} ${r.method || "GET"} ${r.url || ""}`).join("\n"))}</pre>
        <p id="tech-net-empty" class="muted-sm ${netLogs.length ? "hidden" : ""}">No network requests recorded yet.</p>
        <pre id="tech-console-logs" class="code-block ${consoleLogs.length ? "" : "hidden"}" style="margin-top:10px">${esc(consoleLogs.slice(0, 25).map((l) => `[${l.type || "log"}] ${l.text || ""}`).join("\n"))}</pre>
      </div>
    </details>
  `;

  root.querySelector("#btn-run-page")?.addEventListener("click", () => ctx.onRunPage(page, resolved));
  root.querySelector("#detail-account")?.addEventListener("change", (e) => {
    ctx.onAccountChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
  root.querySelector("#detail-browser")?.addEventListener("change", (e) => {
    ctx.onBrowserChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
  root.querySelectorAll("[data-open-story]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const sid = btn.getAttribute("data-open-story") || "";
      if (sid) ctx.onOpenStory?.(sid);
    });
  });
  wireTraceCopyButtons(root);
}

/**
 * Renders a single API Route check & live tester cleanly.
 * @param {HTMLElement} root
 * @param {{
 *   apiRoute: any,
 *   lastVerifyResult: any,
 *   liveResponse: any,
 *   matchedContracts?: any[],
 *   busy: boolean,
 *   accounts: any[],
 *   selectedAccount: string,
 *   selectedMethod: string,
 *   requestBody?: string,
 *   onBodyChange?: (route: string, bodyText: string) => void,
 *   onAccountChange: (id: string) => void,
 *   onMethodChange: (m: string) => void,
 *   onVerifyRoute: (apiRoute: any) => void,
 *   onSendRequest: (apiRoute: any, method: string, bodyText: string) => void,
 * }} ctx
 */
export function renderApiDetail(root, ctx) {
  delete root.dataset.liveJobKey;
  const { apiRoute, lastVerifyResult, liveResponse, busy } = ctx;
  if (!apiRoute) {
    root.innerHTML = `<div class="empty-state"><h3>No API routes discovered</h3><p>API endpoints from Next.js, Go, Phoenix, Python, or Laravel will appear here automatically.</p></div>`;
    return;
  }

  const methods = Array.isArray(apiRoute.methods) && apiRoute.methods.length ? apiRoute.methods : ["GET"];
  const activeMethod = methods.includes(ctx.selectedMethod) ? ctx.selectedMethod : methods[0];
  const needsBody = ["POST", "PUT", "PATCH"].includes(activeMethod);
  const matchedContracts = Array.isArray(ctx.matchedContracts) ? ctx.matchedContracts : [];
  const totalCases = matchedContracts.reduce(
    (sum, c) => sum + (Array.isArray(c?.cases) && c.cases.length ? c.cases.length : 1),
    0
  );

  const depthBadge =
    matchedContracts.length > 0
      ? `<span class="badge badge-spec">Spec-verified · ${totalCases} @http</span>`
      : `<span class="badge badge-smoke">Auto smoke</span>`;

  /** @type {Array<{ method: string, caseName: string, expectedStatus: number | string, fields: string[], contains: string[], withinMs: number | null }>} */
  const contractRows = [];
  for (const contract of matchedContracts) {
    const cases = Array.isArray(contract?.cases) && contract.cases.length ? contract.cases : [null];
    for (const cs of cases) {
      const fields = Array.isArray(cs?.expected_json_fields)
        ? cs.expected_json_fields
        : Array.isArray(cs?.fields)
          ? cs.fields
          : [];
      const contains = Array.isArray(cs?.expected_body_contains) ? cs.expected_body_contains : [];
      contractRows.push({
        method: String(contract?.method || "GET").toUpperCase(),
        caseName: String(cs?.name || contract?.name || "default"),
        expectedStatus: cs?.expected_status != null ? cs.expected_status : "—",
        fields,
        contains,
        withinMs: typeof contract?.within_ms === "number" ? contract.within_ms : null,
      });
    }
  }

  const contractsCardHtml =
    matchedContracts.length > 0
      ? `<div class="card">
           <div class="card-head">
             <h2 class="card-title">Declared @http Contracts (${totalCases} case${totalCases === 1 ? "" : "s"})</h2>
             <span class="badge badge-spec">Spec-verified</span>
           </div>
           <div class="table-wrap">
             <table class="data-table">
               <thead>
                 <tr><th>Method</th><th>Case</th><th>Expected Status</th><th>Assertions</th></tr>
               </thead>
               <tbody>
                 ${contractRows
                   .map((row) => {
                     const assertions = [];
                     if (row.fields.length) {
                       assertions.push(`fields { ${row.fields.join(", ")} }`);
                     }
                     if (row.contains.length) {
                       assertions.push(`contains ${row.contains.map((s) => `"${s}"`).join(", ")}`);
                     }
                     if (row.withinMs != null) {
                       assertions.push(`within ${row.withinMs}ms`);
                     }
                     return `<tr>
                       <td><span class="method-tag">${esc(row.method)}</span></td>
                       <td>${esc(row.caseName)}</td>
                       <td class="mono-sm">${row.expectedStatus !== "—" ? `HTTP ${esc(row.expectedStatus)}` : "—"}</td>
                       <td class="mono-sm muted">${assertions.length ? esc(assertions.join(" · ")) : "Status check"}</td>
                     </tr>`;
                   })
                   .join("")}
               </tbody>
             </table>
           </div>
         </div>`
      : `<div class="coverage-hint">
           <span>This endpoint only runs automatic reachability and auth-gate smoke checks. Add an <code>@http</code> contract comment to verify exact status codes and response fields.</span>
         </div>`;

  const methodOptions = methods
    .map((m) => `<option value="${esc(m)}" ${m === activeMethod ? "selected" : ""}>${esc(m)}</option>`)
    .join("");

  const statusResult = liveResponse || lastVerifyResult || null;
  const httpStatus = typeof statusResult?.status === "number" ? statusResult.status : null;
  const failedCheck = Array.isArray(statusResult?.checks)
    ? statusResult.checks.find((c) => c && c.passed === false)
    : null;
  const errMsg =
    statusResult?.error ||
    statusResult?.observed?.error_text ||
    failedCheck?.detail ||
    null;
  const isHardFail =
    Boolean(statusResult) &&
    (statusResult.passed === false ||
      statusResult.ok === false ||
      Boolean(errMsg) ||
      (httpStatus !== null && httpStatus >= 500));
  const isClientError =
    Boolean(statusResult) && !isHardFail && httpStatus !== null && httpStatus >= 400;

  let statusBadge = `<span class="badge">Not tested</span>`;
  if (busy) statusBadge = `<span class="badge badge-warn">Requesting…</span>`;
  else if (statusResult) {
    const badgeCls = isHardFail ? "badge-fail" : isClientError ? "badge-warn" : "badge-pass";
    const badgeText = httpStatus
      ? `HTTP ${esc(httpStatus)}`
      : isHardFail
        ? "Failed"
        : "Passed";
    statusBadge = `<span class="badge ${badgeCls}">${badgeText}</span>`;
  }

  const durationVal = statusResult?.duration_ms ?? statusResult?.durationMs ?? null;
  let responseSummaryHtml = `<div class="muted-sm">Request completed cleanly.</div>`;
  if (isHardFail) {
    const msg =
      errMsg ||
      (httpStatus !== null ? `Server responded with HTTP ${httpStatus}.` : "API check failed.");
    responseSummaryHtml = `<div class="step-error">${esc(msg)}</div>`;
  } else if (isClientError) {
    responseSummaryHtml = `<div class="step-warn">Request returned HTTP ${esc(httpStatus)} (client error).</div>`;
  }

  const resultCard = statusResult
    ? `<div class="card">
         <div class="card-head">
           <h2 class="card-title">Latest Response</h2>
           <span class="mono-sm muted">${httpStatus !== null ? `HTTP ${esc(httpStatus)}` : ""} ${durationVal != null ? `· ${formatMs(durationVal)}` : ""}</span>
         </div>
         <div class="card-body">
           ${responseSummaryHtml}
         </div>
       </div>`
    : "";

  const rawBodyText = liveResponse
    ? liveResponse.json != null
      ? JSON.stringify(liveResponse.json, null, 2)
      : typeof liveResponse.text === "string" && liveResponse.text.length
        ? liveResponse.text
        : typeof liveResponse.body === "string"
          ? liveResponse.body
          : JSON.stringify(liveResponse.body ?? liveResponse, null, 2)
    : lastVerifyResult
      ? JSON.stringify(lastVerifyResult, null, 2)
      : "";

  const savedBody = typeof ctx.requestBody === "string" ? ctx.requestBody : "{}";

  root.innerHTML = `
    <div class="view-header">
      <div>
        <div class="eyebrow">
          ${methods.map((m) => `<span class="method-tag">${esc(m)}</span>`).join("")}
          <span>${apiRoute.requires_auth ? "Auth required" : "Public endpoint"}</span>
          ${depthBadge}
          ${statusBadge}
        </div>
        <h1 class="page-title page-title-mono">${esc(apiRoute.route)}</h1>
      </div>
      <div class="header-actions">
        ${methods.length > 1 ? `<select id="api-method-select" class="select-compact" aria-label="HTTP method">${methodOptions}</select>` : ""}
        ${renderCompactSelectors({ accounts: ctx.accounts, selectedAccount: ctx.selectedAccount, browsers: [], selectedBrowser: "", showBrowser: false })}
        <button type="button" class="btn btn-primary" id="btn-api-send" ${busy ? "disabled" : ""}>
          ${busy ? `<span class="spinner"></span> Running…` : `▶ Run ${esc(activeMethod)}`}
        </button>
      </div>
    </div>

    ${contractsCardHtml}

    ${
      needsBody
        ? `<div class="card">
             <div class="card-head"><h2 class="card-title">JSON Request Body</h2></div>
             <div class="card-body">
               <textarea id="api-body-input" class="textarea-mono" placeholder='{ "key": "value" }'>${esc(savedBody)}</textarea>
             </div>
           </div>`
        : ""
    }

    ${resultCard}

    <details class="tech-details" data-details-key="api-tech">
      <summary>Technical Details (Response Payload &amp; Route Schema)</summary>
      <div class="tech-details-body">
        <div class="muted-sm" style="margin-bottom:10px">Defined in: <code class="mono-sm">${esc(apiRoute.file_path || "—")}</code></div>
        ${rawBodyText ? `<pre class="code-block">${esc(rawBodyText)}</pre>` : `<p class="muted-sm">Run a request to inspect the raw response payload.</p>`}
      </div>
    </details>
  `;

  const bodyEl = /** @type {HTMLTextAreaElement | null} */ (root.querySelector("#api-body-input"));
  if (bodyEl) {
    bodyEl.addEventListener("input", () => {
      ctx.onBodyChange?.(apiRoute.route, bodyEl.value);
    });
  }
  root.querySelector("#api-method-select")?.addEventListener("change", (e) => {
    ctx.onMethodChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
  root.querySelector("#detail-account")?.addEventListener("change", (e) => {
    ctx.onAccountChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
  root.querySelector("#btn-api-send")?.addEventListener("click", () => {
    const val = bodyEl ? bodyEl.value : savedBody;
    if (bodyEl) ctx.onBodyChange?.(apiRoute.route, val);
    ctx.onSendRequest(apiRoute, activeMethod, needsBody ? val : "");
  });
}

/**
 * Renders pure Business Logic (`@case`) rules cleanly.
 * @param {HTMLElement} root
 * @param {{ cases: any[], results: any[], running: boolean, onRunLogic: () => void }} ctx
 */
export function renderLogicView(root, ctx) {
  delete root.dataset.liveJobKey;
  const resMap = new Map();
  for (const r of ctx.results || []) {
    const fnName = r.component || r.function_name || "";
    const caseName = r.outcome || r.case_name || r.name || "";
    if (fnName || caseName) {
      resMap.set(`${fnName}:${caseName}`, r);
    }
    if (r.scenario_id) {
      resMap.set(String(r.scenario_id), r);
    }
  }

  root.innerHTML = `
    <div class="view-header">
      <div>
        <div class="eyebrow">Business Logic</div>
        <h1 class="page-title">Pure Logic Rules (${ctx.cases.length})</h1>
        <p class="page-sub">Co-located <code>@case</code> contracts verified directly against exported functions.</p>
      </div>
      <div class="header-actions">
        <button type="button" class="btn btn-primary" id="btn-run-logic" ${ctx.running ? "disabled" : ""}>
          ${ctx.running ? `<span class="spinner"></span> Running…` : `▶ Run Logic Checks`}
        </button>
      </div>
    </div>

    ${
      ctx.cases.length
        ? `<div class="card">
             <div class="table-wrap">
             <table class="data-table">
               <thead><tr><th>Status</th><th>Function</th><th>Case</th><th>Expected</th></tr></thead>
               <tbody>
                 ${ctx.cases
                   .map((c) => {
                     const caseName = c.case_name || c.name || "";
                     const r =
                       resMap.get(`${c.function_name}:${caseName}`) ||
                       resMap.get(`${c.function_name}::${caseName}`);
                     const badge = !r
                       ? `<span class="badge">Not run</span>`
                       : r.passed
                         ? `<span class="badge badge-pass">Pass</span>`
                         : `<span class="badge badge-fail">Fail</span>`;
                     const expected = formatLogicExpected(c);
                     const errText = r && !r.passed ? extractLogicResultError(r) : "";
                     return `<tr>
                       <td>${badge}</td>
                       <td class="mono-sm">${esc(c.function_name)}</td>
                       <td>${esc(caseName)}${errText ? `<div class="step-error">${esc(errText)}</div>` : ""}</td>
                       <td class="mono-sm">${esc(expected)}</td>
                     </tr>`;
                   })
                   .join("")}
               </tbody>
             </table>
             </div>
           </div>`
        : `<div class="empty-state"><h3>No logic rules yet</h3><p>Add <code>@case</code> comments above pure domain functions to verify calculations and edge cases instantly.</p></div>`
    }
  `;

  root.querySelector("#btn-run-logic")?.addEventListener("click", ctx.onRunLogic);
}
