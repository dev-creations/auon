// @ts-check
import { esc } from "./formatters.js";

/**
 * Renders the calm, organized Settings view (Runtime, Browsers & Engines, Auth & Accounts, AI Logs, Snapshot).
 * @param {HTMLElement} root
 * @param {{
 *   state: any,
 *   config: any,
 *   availableRuntimes: Array<{ id: string, name: string }>,
 *   browsers: any[],
 *   agentLogs: any,
 *   activeTab: string,
 *   saving: boolean,
 *   onTabChange: (tab: string) => void,
 *   onSaveConfig: (nextCfg: any) => void,
 *   onSaveSnapshot: () => void,
 * }} ctx
 */
export function renderSettingsView(root, ctx) {
  const cfg = structuredClone(ctx.config || ctx.state?.config || {});
  const runtime = ctx.state?.spec?.runtime || null;
  const engines = Array.isArray(cfg?.plugins?.engines) ? cfg.plugins.engines : [];
  const browserEngine = engines.find((e) => e.kind === "browser") || engines.find((e) => e.id === "browser-e2e");
  const apiEngine = engines.find((e) => e.kind === "http-api");
  const storage = cfg.storage || { dir: ".yanluo", auto_gitignore: true, logs_enabled: true, logs_dir: null };
  const accounts = Array.isArray(cfg.accounts) ? cfg.accounts : [];
  const activeTab = ctx.activeTab || "runtime";

  const tabs = [
    { id: "runtime", label: "Runtime" },
    { id: "engines", label: "Browsers & Engines" },
    { id: "auth", label: "Auth & Accounts" },
    { id: "logs", label: "AI Logs & Storage" },
    { id: "snapshot", label: "Snapshot" },
  ];

  const tabsHtml = tabs
    .map(
      (t) =>
        `<button type="button" class="pill-tab ${t.id === activeTab ? "active" : ""}" data-settings-tab="${esc(t.id)}">${esc(t.label)}</button>`
    )
    .join("");

  let panelHtml = "";

  if (activeTab === "runtime") {
    const rtOptions = [
      { id: "auto", name: "Auto-detect (Recommended)" },
      ...(ctx.availableRuntimes || []),
    ];
    const currentAdapter = cfg?.plugins?.runtime?.adapter || "auto";
    panelHtml = `
      <div class="card">
        <div class="card-head">
          <h2 class="card-title">Detected Framework Runtime</h2>
          <span class="badge badge-pass">${esc(runtime?.name || "Generic")}${runtime?.version ? ` · ${esc(runtime.version)}` : ""}</span>
        </div>
        <div class="card-body">
          <div class="form-grid" style="margin-bottom:14px">
            <div class="field">
              <label for="cfg-runtime-adapter">Runtime Adapter</label>
              <select id="cfg-runtime-adapter" class="select-compact">
                ${rtOptions
                  .map(
                    (r) =>
                      `<option value="${esc(r.id)}" ${r.id === currentAdapter ? "selected" : ""}>${esc(r.name)}</option>`
                  )
                  .join("")}
              </select>
              <span class="field-hint">Auto-detects Next.js, Go, Elixir/Phoenix, Python, Laravel, or Generic TypeScript.</span>
            </div>
          </div>
          ${
            runtime?.signals?.length
              ? `<div class="muted-sm">Detected signals: ${esc(runtime.signals.join(" · "))}</div>`
              : ""
          }
        </div>
      </div>`;
  } else if (activeTab === "engines") {
    const selectedBrowsers = new Set(browserEngine?.browsers || ["chromium"]);
    const baseUrl = browserEngine?.base_url || apiEngine?.base_url || "http://localhost:3000";
    panelHtml = `
      <div class="card">
        <div class="card-head"><h2 class="card-title">Target Application URL</h2></div>
        <div class="card-body">
          <div class="form-grid">
            <div class="field">
              <label for="cfg-base-url">Base URL (Live App &amp; APIs)</label>
              <input id="cfg-base-url" class="text-input mono-sm" type="url" value="${esc(baseUrl)}" placeholder="http://localhost:3000" />
              <span class="field-hint">Where your local or staging server is running for Browser and HTTP/API checks.</span>
            </div>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-head"><h2 class="card-title">Browser Matrix (Playwright)</h2></div>
        <div class="check-list">
          ${(ctx.browsers || [])
            .map(
              (b) => `
              <label class="check-row" style="cursor:pointer">
                <div class="check-row-main">
                  <input type="checkbox" data-browser-check="${esc(b.id)}" ${selectedBrowsers.has(b.id) ? "checked" : ""} ${b.available ? "" : "disabled"} />
                  <div class="check-row-copy">
                    <div class="check-row-title">${esc(b.name)}</div>
                    <div class="check-row-detail">${b.available ? `Installed · ${esc(b.engine)}` : `Not installed — run: ${esc(b.install_hint)}`}</div>
                  </div>
                </div>
                <span class="badge ${b.available ? "badge-pass" : ""}">${b.available ? "Ready" : "Missing"}</span>
              </label>`
            )
            .join("")}
        </div>
      </div>`;
  } else if (activeTab === "auth") {
    const authCfg = cfg?.plugins?.auth || {};
    panelHtml = `
      <div class="card">
        <div class="card-head"><h2 class="card-title">Authentication Provider</h2></div>
        <div class="card-body">
          <div class="form-grid">
            <div class="field">
              <label for="cfg-auth-plugin">Auth Plugin</label>
              <select id="cfg-auth-plugin" class="select-compact">
                ${["none", "cookie-login", "bearer-token", "custom-cookie"]
                  .map(
                    (p) => {
                      const cur = authCfg.plugin === "better-auth" ? "cookie-login" : (authCfg.plugin || "none");
                      return `<option value="${esc(p)}" ${cur === p ? "selected" : ""}>${esc(p)}</option>`;
                    }
                  )
                  .join("")}
              </select>
            </div>
            <div class="field">
              <label for="cfg-auth-signin">Sign-In Path</label>
              <input id="cfg-auth-signin" class="text-input mono-sm" value="${esc(authCfg.sign_in_path || "/api/auth/sign-in/email")}" />
            </div>
          </div>
        </div>
      </div>
      <div class="card">
        <div class="card-head"><h2 class="card-title">Configured Test Accounts (${accounts.length})</h2></div>
        <table class="data-table">
          <thead><tr><th>ID</th><th>Label</th><th>Role</th><th>Credential Source</th></tr></thead>
          <tbody>
            ${accounts
              .map(
                (a) => `<tr>
                  <td class="mono-sm">${esc(a.id)}</td>
                  <td>${esc(a.label || a.id)}</td>
                  <td>${esc(a.role || "user")}</td>
                  <td class="mono-sm muted">${esc(a.auth === "none" ? "Anonymous" : a.email_env || a.token_env || a.auth)}</td>
                </tr>`
              )
              .join("")}
          </tbody>
        </table>
      </div>`;
  } else if (activeTab === "logs") {
    panelHtml = `
      <div class="card">
        <div class="card-head"><h2 class="card-title">Storage &amp; AI Agent Logs</h2></div>
        <div class="card-body">
          <div class="form-grid">
            <div class="field">
              <label for="cfg-storage-dir">Yanluo Data Directory</label>
              <input id="cfg-storage-dir" class="text-input mono-sm" value="${esc(storage.dir || ".yanluo")}" />
              <span class="field-hint">Holds SQLite run history and auto-generates <code>.gitignore</code>.</span>
            </div>
            <div class="field">
              <label for="cfg-logs-dir">Custom AI Logs Directory (optional)</label>
              <input id="cfg-logs-dir" class="text-input mono-sm" value="${esc(storage.logs_dir || "")}" placeholder=".yanluo/logs" />
              <span class="field-hint">Writes <code>failures.md</code>, <code>last-run.json</code>, and <code>events.jsonl</code> after every run.</span>
            </div>
          </div>
          <label style="display:inline-flex;align-items:center;gap:8px;margin-top:14px;cursor:pointer">
            <input type="checkbox" id="cfg-logs-enabled" ${storage.logs_enabled !== false ? "checked" : ""} />
            <span>Enable machine-readable AI agent logs</span>
          </label>
        </div>
      </div>
      ${
        ctx.agentLogs?.failures_md
          ? `<details class="tech-details">
               <summary>Preview latest failures.md</summary>
               <div class="tech-details-body"><pre class="code-block">${esc(ctx.agentLogs.failures_md)}</pre></div>
             </details>`
          : ""
      }`;
  } else {
    const hash = ctx.state?.snapshot?.hash ? String(ctx.state.snapshot.hash).slice(0, 12) : "—";
    panelHtml = `
      <div class="card">
        <div class="card-head">
          <h2 class="card-title">Semantic Contract Snapshot</h2>
          <button type="button" class="btn btn-sm btn-primary" id="btn-save-snapshot">Update yanluo.snapshot.json</button>
        </div>
        <div class="card-body">
          <p class="muted-sm">Current hash: <code class="mono-sm">${esc(hash)}</code></p>
          <p class="muted-sm" style="margin-top:6px">Locks extracted contracts and API signatures to detect silent contract drift in CI.</p>
        </div>
      </div>`;
  }

  root.innerHTML = `
    <div class="view-header">
      <div>
        <div class="eyebrow">Configuration</div>
        <h1 class="page-title">Project Settings</h1>
        <p class="page-sub">Stored in <code>yanluo.config.json</code>. Secrets always stay in <code>.env</code>.</p>
      </div>
      <div class="header-actions">
        <button type="button" class="btn btn-primary" id="btn-save-settings" ${ctx.saving ? "disabled" : ""}>
          ${ctx.saving ? "Saving…" : "Save Configuration"}
        </button>
      </div>
    </div>

    <div class="pill-tabs" role="tablist">${tabsHtml}</div>
    ${panelHtml}
  `;

  root.querySelectorAll("[data-settings-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      ctx.onTabChange(btn.getAttribute("data-settings-tab") || "runtime");
    });
  });

  root.querySelector("#btn-save-snapshot")?.addEventListener("click", ctx.onSaveSnapshot);

  root.querySelector("#btn-save-settings")?.addEventListener("click", () => {
    const adapterEl = /** @type {HTMLSelectElement | null} */ (root.querySelector("#cfg-runtime-adapter"));
    if (adapterEl && cfg.plugins?.runtime) {
      cfg.plugins.runtime.adapter = adapterEl.value;
    }

    const baseUrlEl = /** @type {HTMLInputElement | null} */ (root.querySelector("#cfg-base-url"));
    if (baseUrlEl && Array.isArray(cfg.plugins?.engines)) {
      const nextUrl = baseUrlEl.value.trim() || "http://localhost:3000";
      for (const eng of cfg.plugins.engines) {
        if (eng.kind === "browser" || eng.kind === "http-api") {
          eng.base_url = nextUrl;
        }
      }
      if (cfg.plugins.auth) cfg.plugins.auth.base_url = nextUrl;
    }

    const browserBoxes = root.querySelectorAll("[data-browser-check]");
    if (browserBoxes.length > 0 && Array.isArray(cfg.plugins?.engines)) {
      /** @type {string[]} */
      const chosen = [];
      browserBoxes.forEach((el) => {
        const inp = /** @type {HTMLInputElement} */ (el);
        if (inp.checked) chosen.push(inp.getAttribute("data-browser-check") || "chromium");
      });
      const bEng = cfg.plugins.engines.find((e) => e.kind === "browser");
      if (bEng) bEng.browsers = chosen.length ? chosen : ["chromium"];
    }

    const authPluginEl = /** @type {HTMLSelectElement | null} */ (root.querySelector("#cfg-auth-plugin"));
    const authSignInEl = /** @type {HTMLInputElement | null} */ (root.querySelector("#cfg-auth-signin"));
    if (authPluginEl && cfg.plugins?.auth) {
      cfg.plugins.auth.plugin = authPluginEl.value;
      cfg.plugins.auth.enabled = authPluginEl.value !== "none";
    }
    if (authSignInEl && cfg.plugins?.auth) {
      cfg.plugins.auth.sign_in_path = authSignInEl.value.trim();
    }

    const storageDirEl = /** @type {HTMLInputElement | null} */ (root.querySelector("#cfg-storage-dir"));
    const logsDirEl = /** @type {HTMLInputElement | null} */ (root.querySelector("#cfg-logs-dir"));
    const logsEnabledEl = /** @type {HTMLInputElement | null} */ (root.querySelector("#cfg-logs-enabled"));
    if (storageDirEl) {
      cfg.storage = cfg.storage || { dir: ".yanluo", auto_gitignore: true, logs_enabled: true, logs_dir: null };
      cfg.storage.dir = storageDirEl.value.trim() || ".yanluo";
    }
    if (logsDirEl && cfg.storage) {
      const val = logsDirEl.value.trim();
      cfg.storage.logs_dir = val ? val : null;
    }
    if (logsEnabledEl && cfg.storage) {
      cfg.storage.logs_enabled = logsEnabledEl.checked;
    }

    ctx.onSaveConfig(cfg);
  });
}
