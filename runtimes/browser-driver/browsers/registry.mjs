import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

import { chromiumAdapter } from "./chromium.mjs";
import { firefoxAdapter } from "./firefox.mjs";
import { webkitAdapter } from "./webkit.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const require = createRequire(import.meta.url);

const ADAPTERS = new Map([
  [chromiumAdapter.id, chromiumAdapter],
  [firefoxAdapter.id, firefoxAdapter],
  [webkitAdapter.id, webkitAdapter],
]);

export function loadPlaywright() {
  const rootDir = path.resolve(__dirname, "..");
  const candidates = [
    path.join(rootDir, "node_modules", "playwright-core"),
    path.join(rootDir, "node_modules", "playwright"),
  ];
  for (const c of candidates) {
    try {
      const mod = require(c);
      if (mod?.chromium) return mod;
    } catch {}
  }
  throw new Error(
    "playwright-core nicht gefunden. Bitte `npm install` in `runtimes/browser-driver` ausführen."
  );
}

export function normalizeBrowserId(raw) {
  const low = String(raw || "chromium").trim().toLowerCase();
  if (low === "safari" || low === "webkit") return "webkit";
  if (low === "firefox" || low === "gecko") return "firefox";
  return "chromium";
}

export function getBrowserAdapter(id) {
  const norm = normalizeBrowserId(id);
  return ADAPTERS.get(norm) || chromiumAdapter;
}

export function listBrowserAdapters() {
  let pw = null;
  try {
    pw = loadPlaywright();
  } catch {
    return [...ADAPTERS.values()].map((a) => ({
      id: a.id,
      name: a.name,
      engine: a.engine,
      available: false,
      executable_path: null,
      supports_screencast: a.supportsScreencast,
      install_hint: a.installHint,
    }));
  }
  return [...ADAPTERS.values()].map((a) => a.probe(pw));
}

export async function launchBrowserById(id = "chromium", opts = {}) {
  const pw = loadPlaywright();
  const adapter = getBrowserAdapter(id);
  return adapter.launch(pw, opts);
}
