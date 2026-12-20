// @ts-check
import {
  esc,
  formatMs,
  formatStepHuman,
  classifyBrowserItem,
  resolveRoutePath,
} from "./formatters.js";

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
        <span>${esc(urlLabel)}</span>
        <span>${running ? "Live preview…" : esc(statusLabel)}</span>
      </div>
      <div class="preview-stage-body">
        ${
          safeImageUrl
            ? `<img class="preview-img" src="${esc(safeImageUrl)}" alt="Browser preview of ${esc(urlLabel)}" />`
            : `<div class="preview-empty">${running ? "Waiting for browser frame…" : "Click Run to launch a real browser check and capture a live preview."}</div>`
        }
      </div>
    </div>`;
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
 *   onAccountChange: (id: string) => void,
 *   onBrowserChange: (id: string) => void,
 *   onRunFlow: (story: any) => void,
 * }} ctx
 */
export function renderFlowDetail(root, ctx) {
  const { story, lastResult, liveJob } = ctx;
  if (!story) {
    root.innerHTML = `<div class="empty-state"><h3>No user flows yet</h3><p>Add co-located <code>@story</code> JSDoc blocks to pages to verify end-to-end user journeys in a real browser.</p></div>`;
    return;
  }

  const running = Boolean(liveJob?.running);
  const result = liveJob?.result || lastResult || null;
  const cls = result ? classifyBrowserItem(result) : "idle";
  const statusBadge = running
    ? `<span class="badge badge-warn">Running…</span>`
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

  const routeLabel = `${ctx.baseUrl}${story.target || "/"}`;
  const durationLabel = result?.duration_ms ? formatMs(result.duration_ms) : "Ready";
  const netLogs = liveJob?.network_requests || result?.network_requests || [];
  const consoleLogs = liveJob?.console_logs || result?.console_logs || [];

  root.innerHTML = `
    <div class="view-header">
      <div>
        <div class="eyebrow">
          <span>${esc(story.feature || "User Flow")}</span>
          <span>·</span>
          <span>Role: ${esc(story.role || "guest")}</span>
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

    <div class="card">
      <div class="card-head">
        <h2 class="card-title">Steps (${steps.length})</h2>
        <span class="mono-sm muted">${esc(story.target || "/")}</span>
      </div>
      <ol class="step-ledger">${stepRowsHtml}</ol>
      ${cleanupHtml}
    </div>

    ${renderPreviewStage(frameUrl, routeLabel, durationLabel, running)}

    <details class="tech-details">
      <summary>Technical Details (Checks, Network, Source)</summary>
      <div class="tech-details-body">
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
        ${netLogs.length ? `<pre class="code-block">${esc(netLogs.slice(0, 40).map((r) => `${r.status || "…"} ${r.method || "GET"} ${r.url || ""}`).join("\n"))}</pre>` : `<p class="muted-sm">No network trace captured yet.</p>`}
        ${consoleLogs.length ? `<pre class="code-block" style="margin-top:10px">${esc(consoleLogs.slice(0, 25).map((l) => `[${l.type || "log"}] ${l.text || ""}`).join("\n"))}</pre>` : ""}
      </div>
    </details>
  `;

  root.querySelector("#btn-run-flow")?.addEventListener("click", () => ctx.onRunFlow(story));
  root.querySelector("#detail-account")?.addEventListener("change", (e) => {
    ctx.onAccountChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
  root.querySelector("#detail-browser")?.addEventListener("change", (e) => {
    ctx.onBrowserChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
}

/**
 * Renders a single Page check view cleanly.
 * @param {HTMLElement} root
 * @param {{
 *   page: any,
 *   lastResult: any,
 *   liveJob: any,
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
    root.innerHTML = `<div class="empty-state"><h3>No pages discovered</h3><p>Pages from your framework router will appear here automatically.</p></div>`;
    return;
  }

  const running = Boolean(liveJob?.running);
  const result = liveJob?.result || lastResult || null;
  const cls = result ? classifyBrowserItem(result) : "idle";
  const resolved = resolveRoutePath(page.route, ctx.routeParams);

  const statusBadge = running
    ? `<span class="badge badge-warn">Checking…</span>`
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

  root.innerHTML = `
    <div class="view-header">
      <div>
        <div class="eyebrow">
          <span>Page Check</span>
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

    ${checksHtml}
    ${renderPreviewStage(frameUrl, `${ctx.baseUrl}${resolved}`, result?.duration_ms ? formatMs(result.duration_ms) : "Ready", running)}

    <details class="tech-details">
      <summary>Technical Details (Source, Network${netLogs.length ? ` · ${netLogs.length}` : ""})</summary>
      <div class="tech-details-body">
        <div class="muted-sm" style="margin-bottom:10px">File: <code class="mono-sm">${esc(page.file_path || "—")}</code></div>
        ${netLogs.length ? `<pre class="code-block">${esc(netLogs.slice(0, 50).map((r) => `${r.status || "…"} ${r.method || "GET"} ${r.url || ""}`).join("\n"))}</pre>` : `<p class="muted-sm">No network requests recorded yet.</p>`}
        ${consoleLogs.length ? `<pre class="code-block" style="margin-top:10px">${esc(consoleLogs.slice(0, 25).map((l) => `[${l.type || "log"}] ${l.text || ""}`).join("\n"))}</pre>` : ""}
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
}

/**
 * Renders a single API Route check & live tester cleanly.
 * @param {HTMLElement} root
 * @param {{
 *   apiRoute: any,
 *   lastVerifyResult: any,
 *   liveResponse: any,
 *   busy: boolean,
 *   accounts: any[],
 *   selectedAccount: string,
 *   selectedMethod: string,
 *   onAccountChange: (id: string) => void,
 *   onMethodChange: (m: string) => void,
 *   onVerifyRoute: (apiRoute: any) => void,
 *   onSendRequest: (apiRoute: any, method: string, bodyText: string) => void,
 * }} ctx
 */
export function renderApiDetail(root, ctx) {
  const { apiRoute, lastVerifyResult, liveResponse, busy } = ctx;
  if (!apiRoute) {
    root.innerHTML = `<div class="empty-state"><h3>No API routes discovered</h3><p>API endpoints from Next.js, Go, Phoenix, Python, or Laravel will appear here automatically.</p></div>`;
    return;
  }

  const methods = Array.isArray(apiRoute.methods) && apiRoute.methods.length ? apiRoute.methods : ["GET"];
  const activeMethod = methods.includes(ctx.selectedMethod) ? ctx.selectedMethod : methods[0];
  const needsBody = ["POST", "PUT", "PATCH"].includes(activeMethod);

  const methodOptions = methods
    .map((m) => `<option value="${esc(m)}" ${m === activeMethod ? "selected" : ""}>${esc(m)}</option>`)
    .join("");

  const statusResult = liveResponse || lastVerifyResult || null;
  let statusBadge = `<span class="badge">Not tested</span>`;
  if (busy) statusBadge = `<span class="badge badge-warn">Requesting…</span>`;
  else if (statusResult) {
    const ok = statusResult.ok !== false && statusResult.passed !== false && (!statusResult.status || statusResult.status < 500);
    statusBadge = `<span class="badge ${ok ? "badge-pass" : "badge-fail"}">${statusResult.status ? `HTTP ${esc(statusResult.status)}` : ok ? "Passed" : "Failed"}</span>`;
  }

  const durationVal = statusResult?.duration_ms ?? statusResult?.durationMs ?? null;
  const resultCard = statusResult
    ? `<div class="card">
         <div class="card-head">
           <h2 class="card-title">Latest Response</h2>
           <span class="mono-sm muted">${statusResult.status ? `HTTP ${esc(statusResult.status)}` : ""} ${durationVal != null ? `· ${formatMs(durationVal)}` : ""}</span>
         </div>
         <div class="card-body">
           ${statusResult.error ? `<div class="step-error" style="margin-bottom:8px">${esc(statusResult.error)}</div>` : `<div class="muted-sm">Request completed cleanly.</div>`}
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

  root.innerHTML = `
    <div class="view-header">
      <div>
        <div class="eyebrow">
          ${methods.map((m) => `<span class="method-tag">${esc(m)}</span>`).join("")}
          <span>${apiRoute.requires_auth ? "Auth required" : "Public endpoint"}</span>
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

    ${
      needsBody
        ? `<div class="card">
             <div class="card-head"><h2 class="card-title">JSON Request Body</h2></div>
             <div class="card-body">
               <textarea id="api-body-input" class="textarea-mono" placeholder='{ "key": "value" }'>{}</textarea>
             </div>
           </div>`
        : ""
    }

    ${resultCard}

    <details class="tech-details" ${rawBodyText ? "" : ""}>
      <summary>Technical Details (Response Payload &amp; Route Schema)</summary>
      <div class="tech-details-body">
        <div class="muted-sm" style="margin-bottom:10px">Defined in: <code class="mono-sm">${esc(apiRoute.file_path || "—")}</code></div>
        ${rawBodyText ? `<pre class="code-block">${esc(rawBodyText)}</pre>` : `<p class="muted-sm">Run a request to inspect the raw response payload.</p>`}
      </div>
    </details>
  `;

  root.querySelector("#api-method-select")?.addEventListener("change", (e) => {
    ctx.onMethodChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
  root.querySelector("#detail-account")?.addEventListener("change", (e) => {
    ctx.onAccountChange(/** @type {HTMLSelectElement} */ (e.target).value);
  });
  root.querySelector("#btn-api-send")?.addEventListener("click", () => {
    const bodyEl = /** @type {HTMLTextAreaElement | null} */ (root.querySelector("#api-body-input"));
    ctx.onSendRequest(apiRoute, activeMethod, bodyEl ? bodyEl.value : "");
  });
}

/**
 * Renders pure Business Logic (`@case`) rules cleanly.
 * @param {HTMLElement} root
 * @param {{ cases: any[], results: any[], running: boolean, onRunLogic: () => void }} ctx
 */
export function renderLogicView(root, ctx) {
  const resMap = new Map();
  for (const r of ctx.results || []) {
    resMap.set(`${r.function_name}:${r.case_name || r.name}`, r);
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
                     const r = resMap.get(`${c.function_name}:${c.name}`);
                     const badge = !r
                       ? `<span class="badge">Not run</span>`
                       : r.passed
                         ? `<span class="badge badge-pass">Pass</span>`
                         : `<span class="badge badge-fail">Fail</span>`;
                     const expected = c.throws_substring ? `throws "${c.throws_substring}"` : JSON.stringify(c.expected);
                     return `<tr>
                       <td>${badge}</td>
                       <td class="mono-sm">${esc(c.function_name)}</td>
                       <td>${esc(c.name)}${r && !r.passed && r.error ? `<div class="step-error">${esc(r.error)}</div>` : ""}</td>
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
