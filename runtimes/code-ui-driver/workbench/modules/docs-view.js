// @ts-check
import {
  esc,
  formatStepHuman,
  classifyBrowserItem,
  extractBrowserResults,
  formatLogicExpected,
} from "./formatters.js";

/**
 * Renders Living Product Documentation cleanly in the editorial light layout.
 * Updates only the results container on search/filter so the search input keeps focus and selection.
 * @param {HTMLElement} root
 * @param {any} state
 * @param {{ query: string, domain: string, onQuery: (q: string) => void, onDomain: (d: string) => void, onJumpStory: (id: string) => void }} opts
 */
export function renderDocsView(root, state, opts) {
  const spec = state?.spec || {};
  const stories = Array.isArray(spec.stories) ? spec.stories : [];
  const apis = Array.isArray(spec.api_routes) ? spec.api_routes : [];
  const logicCases = Array.isArray(spec.logic_cases) ? spec.logic_cases : [];

  const storyResults = new Map();
  for (const s of extractBrowserResults(state).stories) {
    storyResults.set(s.id || s.story_id, s);
  }

  /** @type {Set<string>} */
  const domains = new Set(["All"]);
  for (const s of stories) domains.add(s.feature || "General");
  const domainList = Array.from(domains);

  let currentQuery = opts.query || "";
  let activeDomain = domainList.includes(opts.domain) ? opts.domain : "All";

  const chipsHtml = domainList
    .map(
      (d) =>
        `<button type="button" class="chip ${d === activeDomain ? "active" : ""}" data-doc-domain="${esc(d)}">${esc(d)}</button>`
    )
    .join("");

  root.innerHTML = `
    <div class="view-header">
      <div>
        <div class="eyebrow">Living Documentation</div>
        <h1 class="page-title">${esc(spec.project_name || "Project")} Specification</h1>
        <p class="page-sub">Generated directly from co-located contracts and verified against real runs.</p>
      </div>
      <div class="header-actions">
        <a class="btn btn-sm" href="/api/docs/markdown?download=1">Download Markdown</a>
        <a class="btn btn-sm btn-primary" href="/api/docs/html?download=1">Download HTML</a>
      </div>
    </div>

    <div class="docs-controls">
      <div class="docs-search-wrap">
        <input id="docs-search-input" class="search-input" type="search" value="${esc(currentQuery)}" placeholder="Search documentation…" aria-label="Search documentation" />
      </div>
      <div id="docs-domain-chips" class="chip-row">${chipsHtml}</div>
    </div>

    <div id="docs-results"></div>
  `;

  const resultsEl = /** @type {HTMLElement | null} */ (root.querySelector("#docs-results"));

  function renderResults() {
    if (!resultsEl) return;

    /** @type {Set<string>} */
    const openDetails = new Set();
    resultsEl.querySelectorAll("details[data-details-key]").forEach((el) => {
      if (/** @type {HTMLDetailsElement} */ (el).open) {
        const key = el.getAttribute("data-details-key");
        if (key) openDetails.add(key);
      }
    });

    const q = currentQuery.trim().toLowerCase();

    const filteredStories = stories.filter((s) => {
      const feat = s.feature || "General";
      if (activeDomain !== "All" && feat !== activeDomain) return false;
      if (!q) return true;
      return `${s.title} ${feat} ${s.target || ""}`.toLowerCase().includes(q);
    });

    const filteredApis = apis.filter((a) => {
      if (!q) return true;
      return `${a.route} ${(a.methods || []).join(" ")}`.toLowerCase().includes(q);
    });

    const filteredLogic = logicCases.filter((c) => {
      if (!q) return true;
      const caseName = c.case_name || c.name || "";
      return `${c.function_name || ""} ${caseName} ${c.module_path || ""}`.toLowerCase().includes(q);
    });

    const storiesHtml = filteredStories.length
      ? filteredStories
          .map((st) => {
            const res = storyResults.get(st.id);
            const status = res ? classifyBrowserItem(res) : "idle";
            const badge =
              status === "pass"
                ? `<span class="badge badge-pass">Verified</span>`
                : status === "fail"
                  ? `<span class="badge badge-fail">Failed</span>`
                  : status === "warn"
                    ? `<span class="badge badge-warn">Warning</span>`
                    : `<span class="badge">Not run</span>`;
            const steps = (st.steps || [])
              .map((step) => `<li>${esc(formatStepHuman(step))}</li>`)
              .join("");
            return `
              <div class="doc-section">
                <div class="view-header" style="margin-bottom:10px">
                  <div>
                    <div class="eyebrow">${esc(st.feature || "General")} · ${esc(st.role || "guest")}</div>
                    <h3 class="doc-section-title" style="margin:0">${esc(st.title)}</h3>
                  </div>
                  <div class="header-actions">
                    ${badge}
                    <button type="button" class="btn btn-sm btn-quiet" data-jump-story="${esc(st.id)}">Open →</button>
                  </div>
                </div>
                <ol style="margin:0;padding-left:18px;color:var(--ink-muted);font-size:12.5px;display:grid;gap:4px">
                  ${steps}
                </ol>
              </div>`;
          })
          .join("")
      : stories.length
        ? `<div class="empty-state"><h3>No matching user flows</h3><p>Try clearing or broadening your search filter.</p></div>`
        : `<div class="empty-state"><h3>No documented user flows yet</h3><p>Add co-located <code>@story</code> JSDoc blocks to pages to build live, executable product documentation.</p></div>`;

    const apisHtml = filteredApis.length
      ? `<details class="tech-details" data-details-key="docs-apis">
           <summary>API Endpoints (${filteredApis.length})</summary>
           <div class="tech-details-body" style="padding:0">
             <div class="table-wrap">
             <table class="data-table">
               <thead><tr><th>Route</th><th>Methods</th><th>Access</th></tr></thead>
               <tbody>
                 ${filteredApis
                   .slice(0, 60)
                   .map(
                     (a) => `<tr>
                       <td class="mono-sm">${esc(a.route)}</td>
                       <td>${(a.methods || []).map((m) => `<span class="method-tag">${esc(m)}</span>`).join(" ")}</td>
                       <td class="muted-sm">${a.requires_auth ? "Auth required" : "Public"}</td>
                     </tr>`
                   )
                   .join("")}
               </tbody>
             </table>
             </div>
           </div>
         </details>`
      : "";

    const logicHtml = filteredLogic.length
      ? `<details class="tech-details" data-details-key="docs-logic">
           <summary>Business Logic Rules (${filteredLogic.length})</summary>
           <div class="tech-details-body" style="padding:0">
             <div class="table-wrap">
             <table class="data-table">
               <thead><tr><th>Function</th><th>Case</th><th>Expected</th></tr></thead>
               <tbody>
                 ${filteredLogic
                   .map(
                     (c) => `<tr>
                       <td class="mono-sm">${esc(c.function_name)}</td>
                       <td>${esc(c.case_name || c.name || "")}</td>
                       <td class="mono-sm">${esc(formatLogicExpected(c))}</td>
                     </tr>`
                   )
                   .join("")}
               </tbody>
             </table>
             </div>
           </div>
         </details>`
      : "";

    resultsEl.innerHTML = `${storiesHtml}${apisHtml}${logicHtml}`;

    resultsEl.querySelectorAll("details[data-details-key]").forEach((el) => {
      const key = el.getAttribute("data-details-key");
      if (key && openDetails.has(key)) {
        /** @type {HTMLDetailsElement} */ (el).open = true;
      }
    });

    resultsEl.querySelectorAll("[data-jump-story]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const id = btn.getAttribute("data-jump-story");
        if (id) opts.onJumpStory(id);
      });
    });
  }

  renderResults();

  const searchEl = /** @type {HTMLInputElement | null} */ (root.querySelector("#docs-search-input"));
  if (searchEl) {
    searchEl.addEventListener("input", () => {
      currentQuery = searchEl.value;
      opts.onQuery(currentQuery);
      renderResults();
    });
  }

  root.querySelectorAll("[data-doc-domain]").forEach((btn) => {
    btn.addEventListener("click", () => {
      activeDomain = btn.getAttribute("data-doc-domain") || "All";
      root.querySelectorAll("[data-doc-domain]").forEach((chip) => {
        chip.classList.toggle("active", chip.getAttribute("data-doc-domain") === activeDomain);
      });
      opts.onDomain(activeDomain);
      renderResults();
    });
  });
}
