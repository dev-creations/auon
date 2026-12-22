// @ts-check

function getCsrfToken() {
  const meta = document.querySelector('meta[name="yanluo-csrf"]');
  return meta ? meta.getAttribute("content") || "" : "";
}

/** @param {string} url @param {RequestInit} [opts] */
async function fetchJson(url, opts = {}) {
  const headers = new Headers(opts.headers || {});
  const csrf = getCsrfToken();
  if (csrf && !headers.has("X-Yanluo-Token")) {
    headers.set("X-Yanluo-Token", csrf);
  }
  try {
    const res = await fetch(url, { ...opts, headers });
    const text = await res.text();
    let data = null;
    try {
      data = text ? JSON.parse(text) : {};
    } catch {
      data = { raw: text };
    }
    return { ok: res.ok && !data?.error, status: res.status, data };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    return { ok: false, status: 0, data: { error: `Network error: ${message}` } };
  }
}

export async function fetchState() {
  const r = await fetchJson("/api/state");
  return r.data;
}

export async function fetchConfigBundle() {
  const r = await fetchJson("/api/config");
  return r.data || {};
}

/** @param {any} config */
export async function postYanluoConfig(config) {
  return fetchJson("/api/config", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(config),
  });
}

export async function fetchBrowserEngines() {
  const r = await fetchJson("/api/browser/engines");
  return Array.isArray(r.data?.browsers) ? r.data.browsers : [];
}

export async function fetchLatestAgentLogs() {
  const r = await fetchJson("/api/logs/latest");
  return r.ok ? r.data : null;
}

export async function fetchHistory(limit = 15) {
  const r = await fetchJson(`/api/history?limit=${limit}`);
  return r.data || { runs: [] };
}

export async function fetchCoverage() {
  const r = await fetchJson("/api/coverage");
  return r.data || null;
}

export async function fetchWatchStatus() {
  const r = await fetchJson("/api/watch/status");
  return r.data || { enabled: false };
}

/** @param {boolean} enabled */
export async function toggleWatch(enabled) {
  const r = await fetchJson("/api/watch/toggle", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ enabled }),
  });
  return r.data || { enabled };
}

/** @param {Record<string, any>} payload */
export async function startVerify(payload = {}) {
  return fetchJson("/api/verify/start", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
}

export async function fetchVerifyStatus() {
  const r = await fetchJson("/api/verify/status");
  return r.data || { job: { running: false } };
}

/** @param {Record<string, any>} payload */
export async function startBrowserRun(payload) {
  return fetchJson("/api/browser/run/start", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
}

/** @param {string} jobId */
export async function fetchBrowserRunStatus(jobId) {
  return fetchJson(`/api/browser/run/status?id=${encodeURIComponent(jobId)}`);
}

/** @param {Record<string, any>} payload */
export async function verifyApiRoute(payload) {
  return fetchJson("/api/verify-api-route", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
}

/** @param {Record<string, any>} payload */
export async function invokeApiRoute(payload) {
  return fetchJson("/api/invoke-api", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
}

export async function reanalyzeProject() {
  return fetchJson("/api/reanalyze", { method: "POST" });
}

export async function saveSnapshot() {
  return fetchJson("/api/snapshot", { method: "POST" });
}

/** @param {Record<string, string>} overrides */
export async function saveEnvOverrides(overrides) {
  return fetchJson("/api/env", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ set: overrides }),
  });
}

/** @param {string} name @param {string} filePath */
export async function selectSandboxComponent(name, filePath) {
  return fetchJson("/api/select-component", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ component: name, file_path: filePath }),
  });
}

/** @param {string} accountId @param {string} baseUrl */
export async function testAccountLogin(accountId, baseUrl) {
  return fetchJson("/api/live-auth/login", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ account_id: accountId, base_url: baseUrl, use_env: true }),
  });
}
