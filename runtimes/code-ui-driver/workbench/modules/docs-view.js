// @ts-check
import { escapeHtml, formatCleanupStepLabel, formatStoryStepLabel } from "./formatters.js";

/**
 * Renders the Living Verified Product Documentation (`Doku`) view.
 * Extracted as a typed ES module to keep the main Workbench controller lean.
 *
 * @param {{
 *   engineState: import("../types.d.ts").FullCheckResult | null,
 *   activeGlobalView: string,
 *   activeDocsDomain: string,
 *   setActiveDocsDomain: (domain: string) => void,
 *   elBadgeDocsCount: HTMLElement | null,
 *   elDocsSubtitle: HTMLElement | null,
 *   elDocsDomainChips: HTMLElement | null,
 *   elDocsSearch: HTMLInputElement | null,
 *   elDocsBody: HTMLElement | null,
 *   switchGlobalView: (view: string, opts?: Record<string, any>) => void,
 *   runVerification: (engineFilter?: string) => void,
 *   setBrowserSubTab: (tab: string) => void,
 *   openBrowserStoryView: (story: import("../types.d.ts").UserStorySpec) => void,
 *   openApiView: (api: import("../types.d.ts").ApiRouteSpec) => void,
 * }} ctx
 */
export function renderLivingDocsView(ctx) {
  const {
    engineState,
    activeGlobalView,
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
  } = ctx;

  if (!engineState) return;
  const stories = engineState.spec.stories || [];
  const apiRoutes = engineState.spec.api_routes || [];
  const logicCases = engineState.spec.logic_cases || [];
  const uiComps = (engineState.spec.ui_components || []).filter((c) => (c.actions || []).length > 0);
  const pages = engineState.spec.pages || [];

  if (elBadgeDocsCount) {
    elBadgeDocsCount.textContent = String(stories.length);
  }
  if (activeGlobalView !== "docs" || !elDocsBody) return;

  /** @type {Map<string, import("../types.d.ts").BranchExecutionResult>} */
  const storyResultById = new Map();
  for (const r of engineState.browser_report?.results || []) {
    if (String(r.scenario_id || "").startsWith("browser_story::")) {
      const sid = String(r.scenario_id).slice("browser_story::".length).split("::")[0];
      if (!storyResultById.has(sid)) storyResultById.set(sid, r);
    }
  }
  for (const r of engineState.story_report?.results || []) {
    if (!storyResultById.has(r.scenario_id)) storyResultById.set(r.scenario_id, r);
  }

  const reports = [
    engineState.logic_report,
    engineState.api_report,
    engineState.story_report,
    engineState.driver_report,
    engineState.browser_report,
  ].filter(Boolean);
  const hasRun = reports.length > 0;
  const totalPassed = reports.reduce((a, r) => a + (r?.passed_branches || 0), 0);
  const totalChecks = reports.reduce((a, r) => a + (r?.total_branches || 0), 0);
  const totalFailed = reports.reduce((a, r) => a + (r?.failed_branches || 0), 0);
  const allOk = hasRun && totalFailed === 0;
  const cov = engineState.coverage || null;
  const rt = engineState.spec.runtime || null;
  const rtText = rt ? `${rt.name}${rt.version ? ` v${rt.version}` : ""}` : "Generic TypeScript";

  if (elDocsSubtitle) {
    elDocsSubtitle.textContent = `${engineState.spec.project_name} · ${stories.length} User Stories · ${apiRoutes.length} APIs · ${logicCases.length} Logik-Regeln · ${pages.length} Pages`;
  }

  /** @type {Map<string, number>} */
  const featureCounts = new Map();
  for (const s of stories) {
    const f = s.feature || "Allgemein";
    featureCounts.set(f, (featureCounts.get(f) || 0) + 1);
  }
  const domains = [...featureCounts.keys()].sort((a, b) => a.localeCompare(b));
  let activeDocsDomain = ctx.activeDocsDomain;
  if (activeDocsDomain !== "all" && !featureCounts.has(activeDocsDomain)) {
    activeDocsDomain = "all";
    ctx.setActiveDocsDomain("all");
  }

  if (elDocsDomainChips) {
    elDocsDomainChips.innerHTML = "";
    const makeChip = (/** @type {string} */ id, /** @type {string} */ label) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `subfilter-chip${activeDocsDomain === id ? " active" : ""}`;
      btn.textContent = label;
      btn.addEventListener("click", () => {
        ctx.setActiveDocsDomain(id);
        renderLivingDocsView({ ...ctx, activeDocsDomain: id });
      });
      return btn;
    };
    elDocsDomainChips.appendChild(makeChip("all", `Alle (${stories.length})`));
    for (const d of domains) {
      elDocsDomainChips.appendChild(makeChip(d, `${d} (${featureCounts.get(d)})`));
    }
  }

  const q = (elDocsSearch?.value || "").trim().toLowerCase();
  const matchesQ = (/** @type {string} */ txt) => !q || String(txt || "").toLowerCase().includes(q);

  const filteredStories = stories.filter((s) => {
    const feat = s.feature || "Allgemein";
    if (activeDocsDomain !== "all" && feat !== activeDocsDomain) return false;
    if (!q) return true;
    const stepsBlob = (s.steps || []).map((st) => formatStoryStepLabel(st)).join(" ");
    return matchesQ(`${s.title} ${feat} ${s.target} ${s.target_file || ""} ${s.description || ""} ${stepsBlob}`);
  });

  const filteredApis = apiRoutes.filter((api) =>
    matchesQ(`${api.route} ${(api.methods || []).join(" ")} ${api.file_path || ""}`)
  );

  elDocsBody.innerHTML = "";

  // 1. Live Verification Stamp Banner
  const stamp = document.createElement("div");
  stamp.className = `docs-stamp-card ${hasRun ? (allOk ? "pass" : "fail") : ""}`;
  const stampPillCls = !hasRun ? "pill-neutral" : allOk ? "pill-pass" : "pill-fail";
  const stampPillTxt = !hasRun ? "○ UNGEPRÜFT" : allOk ? "VERIFIED ✓" : `FAILED (${totalFailed})`;
  stamp.innerHTML = `
    <div class="docs-stamp-main">
      <div class="docs-stamp-title">
        <span class="pill ${stampPillCls}">${stampPillTxt}</span>
        <span>${escapeHtml(engineState.spec.project_name || "Projekt")} · Lebende Produkt-Spezifikation</span>
      </div>
      <div class="docs-stamp-meta">
        <span><strong>${totalPassed}/${totalChecks}</strong> Live-Checks bestanden</span>
        <span>·</span>
        <span>Coverage: <strong>${cov ? `${cov.overall_percent}%` : "—"}</strong></span>
        <span>·</span>
        <span>Runtime: <strong>${escapeHtml(rtText)}</strong></span>
        <span>·</span>
        <span><strong>${stories.length}</strong> co-located @story E2E-Flows</span>
      </div>
    </div>
    <div style="display:flex;gap:6px;flex-wrap:wrap;">
      <button type="button" class="btn btn-small" id="docs-btn-open-status">Status &amp; Verlauf →</button>
      <button type="button" class="btn btn-small btn-primary" id="docs-btn-verify-now">▶ Jetzt neu verifizieren</button>
    </div>
  `;
  stamp.querySelector("#docs-btn-open-status")?.addEventListener("click", () => switchGlobalView("status"));
  stamp.querySelector("#docs-btn-verify-now")?.addEventListener("click", () => runVerification("all"));
  elDocsBody.appendChild(stamp);

  // 2. Co-Located User Stories Section
  const storySec = document.createElement("section");
  storySec.className = "docs-section";
  storySec.innerHTML = `
    <div class="docs-section-head">
      <h3>Verifizierte User Stories (@story · ${filteredStories.length}/${stories.length})</h3>
      <span class="mono-muted">Direkt an den Seiten co-located &amp; in echtem Browser geprüft</span>
    </div>
  `;

  if (filteredStories.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-hint";
    empty.textContent = "Keine User Stories für den aktuellen Filter gefunden.";
    storySec.appendChild(empty);
  } else {
    /** @type {Map<string, import("../types.d.ts").UserStorySpec[]>} */
    const byFeat = new Map();
    for (const s of filteredStories) {
      const f = s.feature || "Allgemein";
      if (!byFeat.has(f)) byFeat.set(f, []);
      byFeat.get(f)?.push(s);
    }

    for (const [feat, list] of [...byFeat.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
      const grp = document.createElement("div");
      grp.className = "docs-feature-group";
      const grpHead = document.createElement("div");
      grpHead.className = "docs-feature-title";
      grpHead.innerHTML = `<span>${escapeHtml(feat)}</span><span class="tab-count">${list.length}</span>`;
      grp.appendChild(grpHead);

      const grid = document.createElement("div");
      grid.className = "docs-story-grid";

      for (const s of list) {
        const res = storyResultById.get(s.id) || null;
        const traceData = res?.trace?.[0]?.data || null;
        const hasWarn = Boolean(
          res && res.passed && (String(res.outcome || "").includes("⚠") || traceData?.warning)
        );
        const stateCls = !res ? "neutral" : !res.passed ? "fail" : hasWarn ? "warn" : "pass";
        const badgeCls =
          stateCls === "pass"
            ? "pill-pass"
            : stateCls === "warn"
              ? "pill-warn"
              : stateCls === "fail"
                ? "pill-fail"
                : "pill-neutral";
        const badgeTxt =
          stateCls === "pass"
            ? `✓ PASS · ${res?.duration_ms || 0}ms`
            : stateCls === "warn"
              ? `⚠ WARN · ${res?.duration_ms || 0}ms`
              : stateCls === "fail"
                ? `✗ FAIL · ${res?.duration_ms || 0}ms`
                : "○ Ungeprüft";

        const shotUrl =
          traceData?.screenshot_url ||
          (traceData?.screenshot_file ? `/api/browser-screenshot/${encodeURIComponent(traceData.screenshot_file)}` : "");
        const role = s.role || "guest";
        const srcFile = s.target_file || s.location?.file || "";

        const card = document.createElement("article");
        card.className = `docs-story-card ${stateCls}`;

        const stepsHtml = (s.steps || [])
          .map((st) => `<li>${escapeHtml(formatStoryStepLabel(st))}</li>`)
          .join("");
        const cleanupItems = s.cleanup || [];
        const cleanupHtml =
          cleanupItems.length > 0
            ? `<div class="docs-cleanup-box"><div class="docs-cleanup-title">Auto-Cleanup (finally)</div><ol class="docs-story-steps">${cleanupItems.map((cl) => `<li>${escapeHtml(formatCleanupStepLabel(cl))}</li>`).join("")}</ol></div>`
            : "";

        card.innerHTML = `
          <div class="docs-story-head">
            <div class="docs-story-title">${escapeHtml(s.title)}</div>
            <span class="pill ${badgeCls}">${escapeHtml(badgeTxt)}</span>
          </div>
          <div class="docs-story-meta">
            <code>${escapeHtml(s.target)}</code>
            <span class="pill pill-neutral">@as ${escapeHtml(role)}</span>
            ${cleanupItems.length > 0 ? `<span class="pill pill-info">Auto-Cleanup (${cleanupItems.length})</span>` : ""}
            ${srcFile ? `<span class="mono-muted" title="${escapeHtml(srcFile)}">${escapeHtml(srcFile)}</span>` : ""}
          </div>
          ${s.description ? `<div class="mono-muted" style="font-size:11.5px;">${escapeHtml(s.description)}</div>` : ""}
          <div class="docs-story-body${shotUrl ? "" : " no-shot"}">
            <div>
              <ol class="docs-story-steps">${stepsHtml}</ol>
              ${cleanupHtml}
            </div>
            ${
              shotUrl
                ? `<a href="${escapeHtml(shotUrl)}" target="_blank" rel="noopener" title="Browser-Screenshot in voller Größe öffnen"><img class="docs-story-shot" src="${escapeHtml(shotUrl)}" alt="Screenshot ${escapeHtml(s.title)}" loading="lazy" /></a>`
                : ""
            }
          </div>
          <div class="docs-story-foot">
            <span class="mono-muted">${(s.steps || []).length} Schritte${cleanupItems.length > 0 ? ` · ${cleanupItems.length} Cleanup` : ""}${res ? ` · ${res.checks?.filter((c) => c.passed).length || 0}/${res.checks?.length || 0} Checks` : ""}</span>
            <button type="button" class="btn btn-small docs-open-story-btn">▶ Im Browser öffnen</button>
          </div>
        `;
        card.querySelector(".docs-open-story-btn")?.addEventListener("click", () => {
          setBrowserSubTab("stories");
          openBrowserStoryView(s);
        });
        grid.appendChild(card);
      }

      grp.appendChild(grid);
      storySec.appendChild(grp);
    }
  }
  elDocsBody.appendChild(storySec);

  // 3. API Reference Section
  const apiSec = document.createElement("section");
  apiSec.className = "docs-section";
  apiSec.innerHTML = `
    <div class="docs-section-head">
      <h3>API-Referenz &amp; Extrahierte Schemas (${filteredApis.length}/${apiRoutes.length})</h3>
      <span class="mono-muted">Automatisch aus Route-Handlern erkannt &amp; gegen Live-Server geprüft</span>
    </div>
  `;
  const apiWrap = document.createElement("div");
  apiWrap.className = "docs-table-wrap";
  const apiTable = document.createElement("table");
  apiTable.className = "docs-table";
  apiTable.innerHTML = `<thead><tr><th>Methoden</th><th>Route</th><th>Auth</th><th>Parameter</th><th>Status</th><th></th></tr></thead><tbody></tbody>`;
  const apiTbody = apiTable.querySelector("tbody");

  for (const api of filteredApis) {
    const matching = (engineState.api_report?.results || []).filter(
      (r) => r.observed?.route === api.route || String(r.component || "").includes(api.route)
    );
    const apiPassed = matching.filter((r) => r.passed).length;
    const apiBadge =
      matching.length === 0
        ? `<span class="pill pill-neutral">○ Ungeprüft</span>`
        : apiPassed === matching.length
          ? `<span class="pill pill-pass">✓ ${apiPassed}/${matching.length}</span>`
          : `<span class="pill pill-fail">✗ ${apiPassed}/${matching.length}</span>`;

    /** @type {string[]} */
    const params = [];
    for (const ms of api.method_schemas || []) {
      for (const p of ms.path_params || []) params.push(`path:${p.name}`);
      for (const p of ms.query_params || []) params.push(`query:${p.name}`);
      for (const p of ms.body_fields || []) params.push(`body:${p.name}`);
    }
    const uniqParams = [...new Set(params)].slice(0, 6);
    const paramTxt =
      uniqParams.length > 0
        ? uniqParams.map((x) => `<code>${escapeHtml(x)}</code>`).join(" ")
        : `<span class="mono-muted">—</span>`;

    const tr = document.createElement("tr");
    tr.innerHTML = `
      <td><code>${escapeHtml((api.methods || []).join(", "))}</code></td>
      <td><code>${escapeHtml(api.route)}</code></td>
      <td>${api.requires_auth ? `<span class="pill pill-warn">🔒 Auth</span>` : `<span class="mono-muted">Public</span>`}</td>
      <td>${paramTxt}</td>
      <td>${apiBadge}</td>
      <td style="text-align:right;"><button type="button" class="link-btn docs-open-api-btn">Inspector →</button></td>
    `;
    tr.querySelector(".docs-open-api-btn")?.addEventListener("click", () => openApiView(api));
    apiTbody?.appendChild(tr);
  }
  apiWrap.appendChild(apiTable);
  apiSec.appendChild(apiWrap);
  elDocsBody.appendChild(apiSec);

  // 4. Business Logic & UI Contracts Summary
  const contractSec = document.createElement("section");
  contractSec.className = "docs-section";
  const logicPassed = engineState.logic_report?.passed_branches || 0;
  const logicTotal = engineState.logic_report?.total_branches || logicCases.length;
  const uiPassed = engineState.driver_report?.passed_branches || 0;
  const uiTotal = engineState.driver_report?.total_branches || (engineState.manifest?.scenarios || []).length;
  contractSec.innerHTML = `
    <div class="docs-section-head">
      <h3>Business-Logik &amp; UI-Verträge</h3>
      <span class="mono-muted">Deterministisch verifiziert durch Auon Core</span>
    </div>
    <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(280px,1fr));gap:12px;">
      <div class="docs-ci-card">
        <div style="display:flex;justify-content:space-between;align-items:center;">
          <strong>Business-Logik-Regeln (@case)</strong>
          <span class="pill ${engineState.logic_report ? (engineState.logic_report.passed ? "pill-pass" : "pill-fail") : "pill-neutral"}">${logicPassed}/${logicTotal}</span>
        </div>
        <div class="mono-muted" style="font-size:12px;">${logicCases.length} dokumentierte Domänenregeln direkt an reinen TypeScript-Funktionen.</div>
        <div><button type="button" class="link-btn" id="docs-goto-logic">Alle Regeln im Status anzeigen →</button></div>
      </div>
      <div class="docs-ci-card">
        <div style="display:flex;justify-content:space-between;align-items:center;">
          <strong>UI-Komponenten-Verträge (@ui.action)</strong>
          <span class="pill ${engineState.driver_report ? (engineState.driver_report.passed ? "pill-pass" : "pill-fail") : "pill-neutral"}">${uiPassed}/${uiTotal}</span>
        </div>
        <div class="mono-muted" style="font-size:12px;">${uiComps.length} Komponenten mit formalisierten Effekt-Branches &amp; Race-Condition-Schutz.</div>
        <div><button type="button" class="link-btn" id="docs-goto-ui">Alle UI-Verträge im Status anzeigen →</button></div>
      </div>
    </div>
  `;
  contractSec.querySelector("#docs-goto-logic")?.addEventListener("click", () => switchGlobalView("status", { statusTab: "logic" }));
  contractSec.querySelector("#docs-goto-ui")?.addEventListener("click", () => switchGlobalView("status", { statusTab: "components" }));
  elDocsBody.appendChild(contractSec);

  // 5. CI/CD Pipeline & AI Logs Snippet
  const ciSec = document.createElement("section");
  ciSec.className = "docs-section";
  const logsDir = engineState.config?.storage?.logs_dir || `${engineState.config?.storage?.dir || ".auon"}/logs`;
  const ciCmd = `auon verify . --driver all --ci --junit auon-junit.xml --summary auon-summary.md\nauon docs . --format html --out docs/product-spec.html`;
  ciSec.innerHTML = `
    <div class="docs-section-head">
      <h3>CI/CD-Pipeline &amp; KI-Logs (<code>${escapeHtml(logsDir)}</code>)</h3>
      <button type="button" class="btn btn-small" id="docs-copy-ci">📋 Kopieren</button>
    </div>
    <div class="docs-ci-card">
      <div class="mono-muted" style="font-size:12px;">
        Schreibt automatisch KI-lesbare Logs (<code>failures.md</code>, <code>last-run.json</code>, <code>events.jsonl</code>) in <code>${escapeHtml(logsDir)}</code> sowie JUnit-XML &amp; <code>$GITHUB_STEP_SUMMARY</code>.
      </div>
      <pre class="docs-ci-code">${escapeHtml(ciCmd)}</pre>
    </div>
  `;
  ciSec.querySelector("#docs-copy-ci")?.addEventListener("click", async (ev) => {
    const btn = /** @type {HTMLButtonElement | null} */ (ev.currentTarget);
    try {
      await navigator.clipboard.writeText(ciCmd);
      if (btn) {
        btn.textContent = "✓ Kopiert";
        setTimeout(() => {
          btn.textContent = "📋 Kopieren";
        }, 1500);
      }
    } catch {}
  });
  elDocsBody.appendChild(ciSec);
}
