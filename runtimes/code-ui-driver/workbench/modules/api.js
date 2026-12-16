// @ts-check

/**
 * Fetches the list of modular browser adapters (Chromium, Firefox, WebKit) and their local install status.
 * @returns {Promise<import("../types.d.ts").BrowserAdapterInfo[]>}
 */
export async function fetchBrowserEngines() {
  try {
    const res = await fetch("/api/browser/engines");
    if (!res.ok) return [];
    const data = await res.json();
    return Array.isArray(data?.browsers) ? data.browsers : [];
  } catch {
    return [];
  }
}

/**
 * Fetches the latest configured AI agent logs (`last-run.json` & `failures.md`).
 * @returns {Promise<{ storage?: import("../types.d.ts").StorageConfig, logs_dir?: string, failures_md_path?: string, last_run_json_path?: string, failures_md?: string | null, last_run?: Record<string, any> | null } | null>}
 */
export async function fetchLatestAgentLogs() {
  try {
    const res = await fetch("/api/logs/latest");
    if (!res.ok) return null;
    return await res.json();
  } catch {
    return null;
  }
}

/**
 * Persists `auon.config.json` via the Workbench backend.
 * @param {import("../types.d.ts").AuonProjectConfig} config
 * @returns {Promise<{ ok: boolean, data: any }>}
 */
export async function postAuonConfig(config) {
  const res = await fetch("/api/config", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(config),
  });
  const data = await res.json();
  return { ok: res.ok && !data.error, data };
}
