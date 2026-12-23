import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

import { getAuthPlugin, resolveAccountEnvCredentials } from "../code-ui-driver/plugins/auth/registry.mjs";
import { launchBrowserById, listBrowserAdapters, normalizeBrowserId } from "./browsers/registry.mjs";
import {
  findUnresolvedTemplates,
  getJsonByDotPath,
  interpolateStepObject,
  interpolateStoryTemplate,
  matchAndCaptureRoute,
} from "./lib/templates.mjs";

function parseArgs(argv) {
  const args = { streamProgress: false, liveStream: false, listBrowsers: false };
  for (let i = 2; i < argv.length; i++) {
    if (argv[i] === "--manifest") args.manifest = argv[++i];
    else if (argv[i] === "--cache") args.cache = argv[++i];
    else if (argv[i] === "--screenshots-dir") args.screenshotsDir = argv[++i];
    else if (argv[i] === "--traces-dir") args.tracesDir = argv[++i];
    else if (argv[i] === "--live-sessions") args.liveSessionsJson = argv[++i];
    else if (argv[i] === "--live-sessions-stdin") args.liveSessionsStdin = true;
    else if (argv[i] === "--only-routes") args.onlyRoutesJson = argv[++i];
    else if (argv[i] === "--only-stories") args.onlyStoriesJson = argv[++i];
    else if (argv[i] === "--single") args.singleJson = argv[++i];
    else if (argv[i] === "--single-stdin") args.singleStdin = true;
    else if (argv[i] === "--list-browsers") args.listBrowsers = true;
    else if (argv[i] === "--stream-progress") args.streamProgress = true;
    else if (argv[i] === "--live-stream") args.liveStream = true;
    else if (argv[i] === "--run-id") args.runId = argv[++i];
  }
  if (!args.tracesDir && args.screenshotsDir) {
    args.tracesDir = path.join(args.screenshotsDir, "..", "browser_traces");
  }
  return args;
}

async function readStdinUtf8() {
  const chunks = [];
  for await (const chunk of process.stdin) {
    chunks.push(typeof chunk === "string" ? Buffer.from(chunk) : chunk);
  }
  return Buffer.concat(chunks).toString("utf8");
}

function sameOrigin(urlA, urlB) {
  try {
    return new URL(urlA).origin === new URL(urlB).origin;
  } catch {
    return false;
  }
}

function emitProgress(enabled, payload) {
  if (!enabled) return;
  try {
    process.stderr.write(`YANLUO_PROGRESS:${JSON.stringify(payload)}\n`);
  } catch {}
}

function emitLive(enabled, payload) {
  if (!enabled) return;
  try {
    process.stderr.write(`YANLUO_BROWSER_LIVE:${JSON.stringify(payload)}\n`);
  } catch {}
}

function parseCookieHeaderToPlaywrightCookies(cookieHeader, baseUrl) {
  if (!cookieHeader || typeof cookieHeader !== "string") return [];
  const cookies = [];
  for (const part of cookieHeader.split(";")) {
    const idx = part.indexOf("=");
    if (idx <= 0) continue;
    const name = part.slice(0, idx).trim();
    const value = part.slice(idx + 1).trim();
    if (!name) continue;
    cookies.push({ name, value, url: baseUrl });
  }
  return cookies;
}

function sampleParamValue(name) {
  const low = String(name || "").toLowerCase();
  if (low === "page") return "2";
  if (low.includes("pinyin")) return "hao3";
  if (low.includes("character")) return encodeURIComponent("好");
  if (low.includes("letter")) return "a";
  if (low.includes("query")) return "ni";
  if (low === "level") return "1";
  if (low.includes("level") || low.includes("slug")) return "hsk-1";
  if (low.endsWith("id") || low.endsWith("_id") || low === "id") return "1";
  return "sample";
}

function parseDynamicSegment(seg) {
  const s = String(seg || "");
  let m;
  // Next.js optional catch-all: [[...param]]
  if ((m = s.match(/^\[\[\.\.\.([^\]]+)\]\]$/))) {
    return { name: m[1].trim(), catchAll: true, optional: true, syntax: "nextjs_opt_catchall" };
  }
  // Next.js catch-all: [...param]
  if ((m = s.match(/^\[\.\.\.([^\]]+)\]$/))) {
    return { name: m[1].trim(), catchAll: true, optional: false, syntax: "nextjs_catchall" };
  }
  // Next.js / SvelteKit / Astro: [param]
  if ((m = s.match(/^\[([^\]]+)\]$/))) {
    return { name: m[1].trim(), catchAll: false, optional: false, syntax: "bracket" };
  }
  // Laravel / Go / OpenAPI / FastAPI: {param}, {param?}, {param:regex}, {...param}
  if ((m = s.match(/^\{(\.\.\.)?([^}:?]+)(?::[^}?]+)?(\?)?\}$/))) {
    return { name: m[2].trim(), catchAll: Boolean(m[1]), optional: Boolean(m[3]), syntax: "brace" };
  }
  // Django / Flask: <param> or <type:param> (e.g. <int:id>, <path:rest>)
  if ((m = s.match(/^<(?:([a-zA-Z_][a-zA-Z0-9_]*):)?([a-zA-Z_][a-zA-Z0-9_]*)>$/))) {
    const typeName = (m[1] || "").toLowerCase();
    return { name: m[2].trim(), catchAll: typeName === "path", optional: false, syntax: "angle" };
  }
  // Express / React Router / Phoenix / Rails: :param or :param?
  if ((m = s.match(/^:([a-zA-Z_][a-zA-Z0-9_]*)(\?)?$/))) {
    return { name: m[1].trim(), catchAll: false, optional: Boolean(m[2]), syntax: "colon" };
  }
  return null;
}

function extractDynamicParams(routePattern) {
  const pathOnly = String(routePattern || "").split("?")[0].split("#")[0];
  const out = [];
  for (const seg of pathOnly.split("/").filter(Boolean)) {
    const dyn = parseDynamicSegment(seg);
    if (dyn) {
      out.push(dyn);
      continue;
    }
    // Also detect embedded bracket/brace/angle tokens inside a segment (e.g. "item-[id]")
    for (const m of seg.matchAll(/\[\[\.\.\.([^\]]+)\]\]|\[\.\.\.([^\]]+)\]|\[([^\]]+)\]|\{(\.\.\.)?([^}:?]+)(?::[^}?]+)?(\?)?\}|<(?:([a-zA-Z_][a-zA-Z0-9_]*):)?([a-zA-Z_][a-zA-Z0-9_]*)>/g)) {
      if (m[1]) out.push({ name: m[1].trim(), catchAll: true, optional: true, syntax: "nextjs_opt_catchall" });
      else if (m[2]) out.push({ name: m[2].trim(), catchAll: true, optional: false, syntax: "nextjs_catchall" });
      else if (m[3]) out.push({ name: m[3].trim(), catchAll: false, optional: false, syntax: "bracket" });
      else if (m[5]) out.push({ name: m[5].trim(), catchAll: Boolean(m[4]), optional: Boolean(m[6]), syntax: "brace" });
      else if (m[8]) out.push({ name: m[8].trim(), catchAll: (m[7] || "").toLowerCase() === "path", optional: false, syntax: "angle" });
    }
  }
  return out;
}

function hasUnresolvedRoutePattern(route) {
  const raw = String(route || "").trim();
  if (!raw || /^https?:\/\//i.test(raw)) return false;
  return extractDynamicParams(raw).length > 0;
}

function materializeBrowserRoute(routePattern, locale = "en") {
  const raw = String(routePattern || "/");
  if (/^https?:\/\//i.test(raw)) return raw;
  const qIdx = raw.indexOf("?");
  const pathPart = qIdx >= 0 ? raw.slice(0, qIdx) : raw;
  const queryPart = qIdx >= 0 ? raw.slice(qIdx) : "";
  const outSegs = [];
  for (const seg of pathPart.split("/")) {
    if (!seg) continue;
    const dyn = parseDynamicSegment(seg);
    if (dyn) {
      const low = dyn.name.toLowerCase();
      if (low === "lang" || low === "locale") {
        outSegs.push(locale);
      } else if (dyn.optional && dyn.catchAll) {
        continue;
      } else if (dyn.catchAll) {
        outSegs.push("sample");
      } else {
        outSegs.push(sampleParamValue(dyn.name));
      }
      continue;
    }
    // Fallback for embedded param tokens inside a segment
    let replaced = seg;
    replaced = replaced.replace(/\[\[\.\.\.[^\]]+\]\]/g, "");
    replaced = replaced.replace(/\[\.\.\.[^\]]+\]/g, "sample");
    replaced = replaced.replace(/\[([^\]]+)\]/g, (_m, name) => {
      const low = String(name).trim().toLowerCase();
      return low === "lang" || low === "locale" ? locale : sampleParamValue(name);
    });
    replaced = replaced.replace(/\{(\.\.\.)?([^}:?]+)(?::[^}?]+)?(\?)?\}/g, (_m, _dots, name) => {
      const low = String(name).trim().toLowerCase();
      return low === "lang" || low === "locale" ? locale : sampleParamValue(name);
    });
    replaced = replaced.replace(/<(?:[a-zA-Z_][a-zA-Z0-9_]*:)?([a-zA-Z_][a-zA-Z0-9_]*)>/g, (_m, name) => {
      const low = String(name).trim().toLowerCase();
      return low === "lang" || low === "locale" ? locale : sampleParamValue(name);
    });
    if (replaced) outSegs.push(replaced);
  }
  const materializedPath = `/${outSegs.join("/")}`.replace(/\/+/g, "/") || "/";
  return queryPart ? `${materializedPath}${queryPart}` : materializedPath;
}

function hasDynamicEntityParam(routePattern) {
  return extractDynamicParams(routePattern).some((d) => {
    const low = d.name.toLowerCase();
    return low !== "lang" && low !== "locale";
  });
}

function isDbEntityParamRoute(routePattern) {
  return extractDynamicParams(routePattern).some((d) => {
    const p = d.name.toLowerCase();
    return (
      p === "id" ||
      p.endsWith("id") ||
      p.endsWith("_id") ||
      (p.includes("slug") && !p.includes("level") && !p.includes("pinyin"))
    );
  });
}

function matchHrefToRoutePattern(hrefPath, routePattern, staticConcreteSet) {
  if (!hrefPath || typeof hrefPath !== "string") return null;
  const clean = hrefPath.split("?")[0].split("#")[0].replace(/\/+$/, "") || "/";
  if (staticConcreteSet && staticConcreteSet.has(clean)) return null;
  const hSegs = clean.split("/").filter(Boolean);
  const pSegs = String(routePattern || "").split("?")[0].split("/").filter(Boolean);
  const params = {};
  let hi = 0;
  for (let pi = 0; pi < pSegs.length; pi++) {
    const ps = pSegs[pi];
    const dyn = parseDynamicSegment(ps);
    if (dyn) {
      if (dyn.catchAll) {
        const remaining = pSegs.length - pi - 1;
        const end = hSegs.length - remaining;
        if (!dyn.optional && end <= hi) return null;
        if (end < hi) return null;
        params[dyn.name] = hSegs.slice(hi, end).join("/");
        hi = end;
        continue;
      }
      if (hi >= hSegs.length) {
        if (dyn.optional) continue;
        return null;
      }
      const hs = hSegs[hi++];
      const low = dyn.name.toLowerCase();
      if (low === "lang" || low === "locale") {
        if (hs !== "en") return null;
      } else {
        if (!hs || hs === "new" || hs === "create" || hs === "edit") return null;
      }
      params[dyn.name] = hs;
    } else {
      if (hi >= hSegs.length || ps !== hSegs[hi]) return null;
      hi++;
    }
  }
  if (hi !== hSegs.length) return null;
  return { concrete: clean, params };
}

function apiPathMatches(actualPath, expectedPath) {
  const actFull = String(actualPath || "");
  const expFull = String(expectedPath || "");
  if (!expFull) return false;
  if (actFull === expFull) return true;
  if (expFull.includes("?")) {
    return actFull === expFull;
  }
  const stripTrailing = (p) => p.replace(/\/+$/, "") || "/";
  const actQIdx = actFull.indexOf("?");
  const actPathname = stripTrailing(actQIdx >= 0 ? actFull.slice(0, actQIdx) : actFull);
  const expPathname = stripTrailing(expFull);
  if (actPathname === expPathname) return true;
  if (expPathname === "/") return actPathname.startsWith("/");
  return actPathname.startsWith(`${expPathname}/`);
}

function resolveInitialStoryRoute({ initialRoute, story, routeParams = {}, discoveredRoutes = {} }) {
  const rawCandidate = initialRoute ? String(initialRoute).trim() : "";
  if (rawCandidate && !hasUnresolvedRoutePattern(rawCandidate)) {
    return rawCandidate.startsWith("http") || rawCandidate.startsWith("/") ? rawCandidate : `/${rawCandidate}`;
  }
  const lookupKeys = [rawCandidate, story?.target].filter(Boolean);
  for (const key of lookupKeys) {
    if (routeParams?.[key]) {
      return materializeBrowserRoute(routeParams[key]);
    }
  }
  for (const key of lookupKeys) {
    if (discoveredRoutes?.[key]) {
      return materializeBrowserRoute(discoveredRoutes[key]);
    }
  }
  if (rawCandidate) {
    return materializeBrowserRoute(rawCandidate);
  }
  if (story?.target_kind === "page" && story?.target) {
    return materializeBrowserRoute(story.target);
  }
  return "/";
}

function isGuestRoleName(role) {
  const low = String(role || "").trim().toLowerCase();
  return !low || low === "guest" || low === "anon" || low === "anonymous";
}

function findMatchingEntryByRole(entries, requestedRole) {
  const raw = String(requestedRole || "").trim();
  if (!raw) return null;
  const exact = entries.find((v) => v.account?.id === raw || v.account?.role === raw);
  if (exact) return exact;
  const low = raw.toLowerCase();
  return (
    entries.find(
      (v) =>
        String(v.account?.id || "").trim().toLowerCase() === low ||
        String(v.account?.role || "").trim().toLowerCase() === low
    ) || null
  );
}

function resolveStoryAuthForRole(requestedRole, authByAccount, failuresByAccount = null) {
  const raw = String(requestedRole || "").trim();
  if (!raw) return { ok: true, mode: "unspecified", session: null, error: null };
  if (isGuestRoleName(raw)) return { ok: true, mode: "guest", session: null, error: null };

  const activeEntries = authByAccount ? [...authByAccount.values()] : [];
  const matched = findMatchingEntryByRole(activeEntries, raw);
  if (matched) {
    return { ok: true, mode: "authenticated", session: matched, error: null };
  }

  const failedEntries = failuresByAccount ? [...failuresByAccount.values()] : [];
  const failedMatch = findMatchingEntryByRole(failedEntries, raw);
  const available = activeEntries.map((v) => `${v.account.id} (role=${v.account.role})`).join(", ") || "none";
  const error = failedMatch
    ? `Story requires @as ${raw}, but authentication for account "${failedMatch.account.id}" (role=${failedMatch.account.role}) failed: ${failedMatch.reason}.`
    : `Story requires @as ${raw}, but no authenticated session is available for role/account "${raw}" (active sessions: ${available}). Configure an account with matching id/role in yanluo.config.json and ensure its credentials/session are ready.`;
  return { ok: false, mode: "missing_auth", session: null, error };
}

function loadDiscoveredRoutes(cacheDir) {
  if (!cacheDir) return {};
  const fp = path.join(cacheDir, "discovered-routes.json");
  try {
    if (fs.existsSync(fp)) {
      const raw = JSON.parse(fs.readFileSync(fp, "utf8"));
      if (raw && typeof raw === "object") return raw;
    }
  } catch {}
  return {};
}

function saveDiscoveredRoutes(cacheDir, mapObj) {
  if (!cacheDir) return;
  try {
    fs.mkdirSync(cacheDir, { recursive: true });
    fs.writeFileSync(path.join(cacheDir, "discovered-routes.json"), JSON.stringify(mapObj, null, 2));
  } catch {}
}

function isLongLivedDevRequest(req) {
  const rtype = req.resourceType();
  if (rtype === "eventsource" || rtype === "websocket") return true;
  const url = req.url() || "";
  return /\/_next\/(webpack-)?hmr|turbopack-hmr|\.hot-update\.|__nextjs_original-stack-frames|__nextjs_source-map/i.test(url);
}

async function isolateDevHmrSockets(page) {
  try {
    // Next.js 16 Turbopack uses /_next/hmr for dev RSC/Suspense handshakes as well as HMR.
    // Forward all legitimate frames 1:1 and drop ONLY dev-only full-page reload loops
    // ("reloadPage" / "HMR hash mismatch" / turbopack "restart") so streaming & notFound() complete normally.
    await page.routeWebSocket(/\/_next\/(webpack-)?hmr|\/@vite\/client|\/sockjs-node/i, (ws) => {
      try {
        const server = ws.connectToServer();
        server.onMessage((msg) => {
          if (
            typeof msg === "string" &&
            (msg.includes('"reloadPage"') ||
              msg.includes("HMR hash mismatch") ||
              (msg.includes('"turbopack-message"') && msg.includes('"type":"restart"')))
          ) {
            return;
          }
          try {
            ws.send(msg);
          } catch {}
        });
        ws.onMessage((msg) => {
          try {
            server.send(msg);
          } catch {}
        });
      } catch {}
    });
  } catch {}
}

function createNetworkTracker(page, cleanBase, startedAt, onUpdate = null) {
  const pendingRequests = new Set();
  const entryByReq = new Map();
  const entries = [];
  const jsonBodies = new Map();
  const jsonSettled = new Set();
  let baseOrigin = "";
  try {
    baseOrigin = new URL(cleanBase).origin;
  } catch {}
  let totalTracked = 0;
  let lastActivityAt = Date.now();
  let seq = 0;

  page.on("request", (req) => {
    if (isLongLivedDevRequest(req)) return;
    pendingRequests.add(req);
    totalTracked++;
    const now = Date.now();
    lastActivityAt = now;
    let reqPath = req.url();
    let host = "";
    let sameOrigin = false;
    try {
      const u = new URL(req.url());
      reqPath = u.pathname + u.search;
      host = u.host;
      sameOrigin = u.origin === baseOrigin;
    } catch {}
    const entry = {
      id: ++seq,
      method: req.method(),
      path: reqPath,
      host,
      same_origin: sameOrigin,
      resource_type: req.resourceType(),
      status: null,
      state: "pending",
      started_ms: Math.max(0, now - startedAt),
      duration_ms: null,
      size_bytes: null,
    };
    entryByReq.set(req, { entry, t0: now });
    if (entries.length < 160) entries.push(entry);
    if (onUpdate) onUpdate();
  });

  page.on("response", async (res) => {
    const req = res.request();
    const rec = entryByReq.get(req);
    if (!rec) return;
    rec.entry.status = res.status();
    try {
      const hdrs = res.headers();
      const cl = hdrs["content-length"];
      if (cl) rec.entry.size_bytes = Number(cl) || null;
      const ct = String(hdrs["content-type"] || "").toLowerCase();
      if (
        rec.entry.same_origin &&
        (ct.includes("application/json") || ct.includes("+json")) &&
        (rec.entry.path.startsWith("/api/") || rec.entry.resource_type === "fetch" || rec.entry.resource_type === "xhr")
      ) {
        const parsedJson = await res.json().catch(() => null);
        if (parsedJson !== null && parsedJson !== undefined) {
          jsonBodies.set(rec.entry.id, parsedJson);
        }
      }
    } catch {}
    finally {
      jsonSettled.add(rec.entry.id);
    }
    if (onUpdate) onUpdate();
  });

  page.on("requestfinished", (req) => {
    const now = Date.now();
    const rec = entryByReq.get(req);
    if (rec) {
      rec.entry.duration_ms = Math.max(1, now - rec.t0);
      rec.entry.state = rec.entry.status && rec.entry.status >= 400 ? "error" : "done";
    }
    if (pendingRequests.delete(req)) {
      lastActivityAt = now;
    }
    if (onUpdate) onUpdate();
  });

  page.on("requestfailed", (req) => {
    const now = Date.now();
    const rec = entryByReq.get(req);
    if (rec) {
      rec.entry.duration_ms = Math.max(1, now - rec.t0);
      rec.entry.state = "error";
      if (!rec.entry.status) rec.entry.status = 0;
      rec.entry.error = req.failure()?.errorText || "failed";
      jsonSettled.add(rec.entry.id);
    }
    if (pendingRequests.delete(req)) {
      lastActivityAt = now;
    }
    if (onUpdate) onUpdate();
  });

  return {
    pendingRequests,
    entries,
    getJsonBody: (id) => jsonBodies.get(id),
    isJsonSettled: (id) => jsonSettled.has(id),
    getTotalTracked: () => totalTracked,
    getLastActivityAt: () => lastActivityAt,
    getPendingUrls: () =>
      [...pendingRequests].slice(0, 8).map((r) => {
        try {
          const u = new URL(r.url());
          return `${r.method()} ${u.pathname}${u.search}`;
        } catch {
          return r.url();
        }
      }),
  };
}

async function startLiveScreencast(context, page, { enabled, screenshotsDir, runId, onFrame }) {
  if (!enabled || !screenshotsDir) {
    return { stop: async () => {} };
  }
  fs.mkdirSync(screenshotsDir, { recursive: true });
  const liveFile = `live_${String(runId || Date.now()).replace(/[^a-zA-Z0-9_-]/g, "")}.jpg`;
  const livePath = path.join(screenshotsDir, liveFile);
  const tmpPath = `${livePath}.tmp`;
  let cdp = null;
  let stopped = false;
  let busy = false;
  let frameSeq = 0;

  try {
    cdp = await context.newCDPSession(page);
  } catch {
    cdp = null;
  }

  const captureOnce = async () => {
    if (stopped || busy) return;
    busy = true;
    try {
      let buf = null;
      if (cdp) {
        const res = await cdp.send("Page.captureScreenshot", { format: "jpeg", quality: 64 });
        if (res?.data) buf = Buffer.from(res.data, "base64");
      } else {
        buf = await page.screenshot({ type: "jpeg", quality: 64, timeout: 1500 });
      }
      if (buf && !stopped) {
        fs.writeFileSync(tmpPath, buf);
        fs.renameSync(tmpPath, livePath);
        frameSeq++;
        if (onFrame) onFrame({ liveFile, frameSeq });
      }
    } catch {}
    busy = false;
  };

  const timer = setInterval(() => {
    captureOnce();
  }, 380);

  return {
    captureNow: captureOnce,
    stop: async () => {
      stopped = true;
      clearInterval(timer);
      try {
        if (fs.existsSync(tmpPath)) fs.unlinkSync(tmpPath);
      } catch {}
      try {
        await cdp?.detach();
      } catch {}
    },
  };
}

async function waitForPageFullyLoaded(page, tracker, { quietMs = 550, stallMs = 2400, maxWaitMs = 15000 } = {}) {
  const started = Date.now();
  let lastLoadingCount = 0;
  let settled = false;
  let stalled = false;
  let lastDomSig = "";
  let lastDomChangeAt = started;

  while (Date.now() - started < maxWaitMs) {
    const idleFor = Date.now() - tracker.getLastActivityAt();
    if (tracker.pendingRequests.size === 0 && idleFor >= quietMs) {
      try {
        const state = await page.evaluate(() => {
          const ready = document.readyState === "complete";
          // Count visible loading skeletons / spinners INSIDE the viewport + unresolved Next.js Suspense boundaries
          const isVisibleInViewport = (el) => {
            if (!el || !(el instanceof Element)) return false;
            const style = window.getComputedStyle(el);
            if (style.display === "none" || style.visibility === "hidden" || parseFloat(style.opacity || "1") === 0) {
              return false;
            }
            const rect = el.getBoundingClientRect();
            return (
              rect.width > 0 &&
              rect.height > 0 &&
              rect.bottom > 0 &&
              rect.top < window.innerHeight &&
              rect.right > 0 &&
              rect.left < window.innerWidth
            );
          };
          const skeletons = Array.from(
            document.querySelectorAll(
              '.animate-pulse, .animate-spin, [aria-busy="true"], [role="progressbar"], [data-loading="true"], [data-skeleton="true"]'
            )
          ).filter(isVisibleInViewport);
          const pendingSuspense = document.querySelectorAll('template[id^="B:"]').length;
          const bodyLen = (document.body?.innerText || "").trim().length;
          return {
            ready,
            loadingCount: skeletons.length + pendingSuspense,
            bodyLen,
          };
        });

        lastLoadingCount = state.loadingCount;
        const domSig = `${state.loadingCount}:${state.bodyLen}`;
        if (domSig !== lastDomSig) {
          lastDomSig = domSig;
          lastDomChangeAt = Date.now();
        }

        if (state.ready && state.loadingCount === 0) {
          // Double-check after a short beat that no chained useEffect fetch started
          await page.waitForTimeout(160);
          if (tracker.pendingRequests.size === 0 && Date.now() - tracker.getLastActivityAt() >= quietMs) {
            settled = true;
            break;
          }
        } else if (state.ready && state.loadingCount > 0) {
          // DOM stall detection: if network has been completely quiet AND DOM hasn't changed for >= stallMs,
          // the skeleton is stuck — fail fast instead of burning 15s waiting!
          if (idleFor >= stallMs && Date.now() - lastDomChangeAt >= stallMs) {
            stalled = true;
            break;
          }
        }
      } catch (err) {
        const msg = String(err?.message || err);
        if (/Execution context was destroyed|Cannot find context|navigation/i.test(msg)) {
          await page.waitForLoadState("load", { timeout: 6000 }).catch(() => {});
          lastDomChangeAt = Date.now();
        }
      }
    }
    await page.waitForTimeout(120);
  }

  // Wait for web fonts to finish rendering before screenshot
  await page
    .evaluate(() => (document.fonts && document.fonts.ready ? document.fonts.ready : Promise.resolve()))
    .catch(() => {});

  return {
    settled,
    stalled,
    waitMs: Date.now() - started,
    pendingCount: tracker.pendingRequests.size,
    pendingUrls: tracker.getPendingUrls(),
    totalTrackedRequests: tracker.getTotalTracked(),
    activeLoadingIndicators: lastLoadingCount,
  };
}

function slugFileName(prefix, ext = ".png") {
  const clean = String(prefix || "page")
    .replace(/[^a-zA-Z0-9_-]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 48);
  const hash = crypto.createHash("sha1").update(`${prefix}_${Date.now()}_${Math.random()}`).digest("hex").slice(0, 8);
  return `${clean || "shot"}_${hash}${ext}`;
}

function relaxJsObjectToJson(input) {
  const raw = String(input ?? "");
  try {
    JSON.parse(raw);
    return raw;
  } catch {}

  let out = "";
  let i = 0;
  while (i < raw.length) {
    const ch = raw[i];
    if (ch === '"') {
      out += ch;
      i++;
      while (i < raw.length) {
        const c = raw[i];
        out += c;
        if (c === "\\" && i + 1 < raw.length) {
          out += raw[++i];
        } else if (c === '"') {
          i++;
          break;
        }
        i++;
      }
      continue;
    }
    if (ch === "'") {
      out += '"';
      i++;
      while (i < raw.length) {
        const c = raw[i];
        if (c === "\\" && i + 1 < raw.length) {
          const next = raw[++i];
          if (next === "'") out += "'";
          else if (next === '"') out += '\\"';
          else out += "\\" + next;
          i++;
          continue;
        }
        if (c === '"') {
          out += '\\"';
          i++;
          continue;
        }
        if (c === "'") {
          out += '"';
          i++;
          break;
        }
        out += c;
        i++;
      }
      continue;
    }
    if (ch === ",") {
      let j = i + 1;
      while (j < raw.length && /\s/.test(raw[j])) j++;
      if (j < raw.length && (raw[j] === "}" || raw[j] === "]")) {
        i++;
        continue;
      }
      out += ch;
      i++;
      continue;
    }
    if (/[A-Za-z_$]/.test(ch)) {
      const start = i;
      while (i < raw.length && /[A-Za-z0-9_$-]/.test(raw[i])) i++;
      const ident = raw.slice(start, i);
      let j = i;
      while (j < raw.length && /\s/.test(raw[j])) j++;
      if (j < raw.length && raw[j] === ":") {
        out += `"${ident}"`;
      } else {
        out += ident;
      }
      continue;
    }
    out += ch;
    i++;
  }

  try {
    JSON.parse(out);
    return out;
  } catch {
    return raw;
  }
}

function runStoryHook(projectRoot, hookName, cmdStr, timeoutMs = 30000, envExtra = {}) {
  const cmd = String(cmdStr || "").trim();
  if (!cmd) return { ok: true, skipped: true, durationMs: 0, detail: "" };
  const effectiveTimeout = Number(timeoutMs) > 0 ? Number(timeoutMs) : 30000;
  const started = Date.now();
  const res = spawnSync(cmd, {
    shell: true,
    cwd: projectRoot || process.cwd(),
    timeout: effectiveTimeout,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, ...envExtra },
  });
  const durationMs = Date.now() - started;
  if (res.error) {
    const timedOut = res.error.code === "ETIMEDOUT";
    return {
      ok: false,
      durationMs,
      detail: timedOut
        ? `${hookName} timed out after ${effectiveTimeout}ms (${cmd})`
        : `${hookName} failed to execute: ${res.error.message || String(res.error)}`,
    };
  }
  if (res.status !== 0) {
    const stderr = String(res.stderr || "").trim();
    const stdout = String(res.stdout || "").trim();
    const snippet = (stderr || stdout).replace(/\s+/g, " ").slice(0, 240);
    return {
      ok: false,
      durationMs,
      detail: `${hookName} exited with code ${res.status} (${durationMs}ms)${snippet ? `: ${snippet}` : ""}`,
    };
  }
  return {
    ok: true,
    durationMs,
    detail: `${hookName} succeeded (${durationMs}ms)`,
  };
}

async function createAuthContext(browser, { baseUrl, viewport, cookie, authHeaders, storageState = null }) {
  const extraHTTPHeaders = {};
  let mergedCookie = cookie || "";
  if (authHeaders && typeof authHeaders === "object") {
    for (const [k, v] of Object.entries(authHeaders)) {
      if (k.toLowerCase() === "cookie") {
        if (!mergedCookie && typeof v === "string") mergedCookie = v;
      } else if (typeof v === "string") {
        extraHTTPHeaders[k] = v;
      }
    }
  }
  const contextOptions = {
    viewport: viewport || { width: 1280, height: 800 },
  };
  if (storageState) {
    contextOptions.storageState = storageState;
  }
  const context = await browser.newContext(contextOptions);
  // Scope auth headers strictly to the target app's origin so third-party CDNs/analytics never receive tokens.
  if (Object.keys(extraHTTPHeaders).length > 0 && baseUrl) {
    await context.route("**/*", async (route) => {
      const req = route.request();
      if (sameOrigin(req.url(), baseUrl)) {
        await route.continue({
          headers: {
            ...req.headers(),
            ...extraHTTPHeaders,
          },
        });
      } else {
        await route.continue();
      }
    });
  }
  const pwCookies = parseCookieHeaderToPlaywrightCookies(mergedCookie, baseUrl);
  if (pwCookies.length > 0) {
    await context.addCookies(pwCookies);
  }
  return context;
}

function matchRuntimeWarningRule(source, message, warningRules) {
  const rules = Array.isArray(warningRules) ? warningRules : [];
  const low = String(message || "").toLowerCase();
  for (const rule of rules) {
    if (!rule || rule.enabled === false) continue;
    const ruleSrc = String(rule.source || "any").toLowerCase();
    if (ruleSrc !== "any" && ruleSrc !== source) continue;
    const pats = Array.isArray(rule.match_all) ? rule.match_all : [];
    if (pats.length === 0) continue;
    if (pats.every((p) => low.includes(String(p || "").toLowerCase()))) {
      return rule;
    }
  }
  return null;
}

function partitionRuntimeWarnings(source, items, getText, warningRules, bucketMap) {
  const hard = [];
  for (const item of items || []) {
    const text = String(getText(item) || "");
    const rule = matchRuntimeWarningRule(source, text, warningRules);
    if (rule) {
      let entry = bucketMap.get(rule.id);
      if (!entry) {
        entry = { rule, source, messages: [] };
        bucketMap.set(rule.id, entry);
      }
      entry.messages.push(text);
    } else {
      hard.push(item);
    }
  }
  return hard;
}

function buildRuntimeWarningChecks(bucketMap, runtimeName) {
  const rtTag = runtimeName ? `${runtimeName} · ` : "";
  const out = [];
  for (const entry of bucketMap.values()) {
    const r = entry.rule;
    const extra = entry.messages.length > 1 ? ` (+${entry.messages.length - 1} more)` : "";
    const ref = r.reference ? ` [${r.reference}]` : "";
    out.push({
      label: `Runtime warning (${rtTag}${r.label})`,
      passed: true,
      warning: true,
      warning_kind: "runtime",
      rule_id: r.id,
      detail: `${entry.messages[0]}${extra} — ${r.reason}${ref}`,
    });
  }
  return out;
}

async function runPageCheckInBrowser(browser, {
  baseUrl,
  route,
  accountId = "guest",
  cookie = "",
  authHeaders = null,
  viewport = { width: 1280, height: 800 },
  screenshotsDir,
  tracesDir = null,
  browserLabel = "Chromium",
  liveStream = false,
  runId = "",
  sharedContext = null,
  chunkTracing = false,
  usedFallbackPlaceholder = false,
  runtimeWarningRules = [],
  runtimeName = "",
}) {
  const cleanBase = String(baseUrl || "http://localhost:3000").replace(/\/+$/, "");
  const concretePath = route.startsWith("http") ? route : materializeBrowserRoute(route);
  const fullUrl = concretePath.startsWith("http") ? concretePath : `${cleanBase}${concretePath}`;

  const started = Date.now();
  const ownsContext = !sharedContext;
  const context = sharedContext || (await createAuthContext(browser, { baseUrl: cleanBase, viewport, cookie, authHeaders }));
  let tracingActive = false;
  let chunkActive = false;
  if (ownsContext) {
    try {
      await context.tracing.start({ screenshots: true, snapshots: true, sources: false, title: concretePath });
      tracingActive = true;
    } catch {}
  } else if (chunkTracing) {
    try {
      await context.tracing.startChunk({ title: concretePath });
      chunkActive = true;
    } catch {}
  }
  const page = await context.newPage();
  await isolateDevHmrSockets(page);

  const consoleLogs = [];
  const pageErrors = [];
  let currentPhase = `Loading ${concretePath}…`;
  let lastLiveFrame = null;
  let lastFrameSeq = 0;
  let lastEmitAt = 0;

  let tracker = null;
  const pushLiveSnapshot = (force = false) => {
    if (!liveStream || !tracker) return;
    const now = Date.now();
    if (!force && now - lastEmitAt < 180) return;
    lastEmitAt = now;
    emitLive(true, {
      phase: currentPhase,
      url: page.url() || fullUrl,
      browser: browserLabel,
      elapsed_ms: now - started,
      live_frame_url: lastLiveFrame ? `/api/browser-screenshot/${lastLiveFrame}` : null,
      frame_seq: lastFrameSeq,
      pending_count: tracker.pendingRequests.size,
      total_requests: tracker.getTotalTracked(),
      network_requests: tracker.entries.slice(-100),
      console_logs: consoleLogs.slice(-40),
    });
  };

  tracker = createNetworkTracker(page, cleanBase, started, () => pushLiveSnapshot(false));
  const screencast = await startLiveScreencast(context, page, {
    enabled: liveStream,
    screenshotsDir,
    runId: runId || `${Date.now()}`,
    onFrame: ({ liveFile, frameSeq }) => {
      lastLiveFrame = liveFile;
      lastFrameSeq = frameSeq;
      pushLiveSnapshot(true);
    },
  });

  page.on("console", (msg) => {
    const type = msg.type();
    if (type === "error" || type === "warning" || type === "log") {
      consoleLogs.push({ type, text: msg.text().slice(0, 400) });
      pushLiveSnapshot(false);
    }
  });
  page.on("pageerror", (err) => {
    pageErrors.push(err?.message || String(err));
    pushLiveSnapshot(true);
  });

  let navStatus = 0;
  let navError = null;
  let finalUrl = fullUrl;
  let title = "";
  let layout = { width: viewport.width, height: viewport.height, scrollWidth: 0, clientWidth: 0, hasHorizontalOverflow: false, bodyTextLen: 0, heading: "", isSoft404: false };
  let discoveredLinks = [];
  let loadState = { settled: false, waitMs: 0, pendingCount: 0, pendingUrls: [], totalTrackedRequests: 0, activeLoadingIndicators: 0 };
  let screenshotFile = null;
  let traceFile = null;
  let durationMs = 0;
  let networkRequests = [];
  let hardPageErrors = [];
  let failedApiCalls = [];
  let runtimeWarningMap = new Map();
  let checks = [];
  let hasWarning = false;
  let warningReasons = [];
  let passed = false;

  try {
    pushLiveSnapshot(true);
    // 1. Wait for full `load` (HTML stream + Suspense chunks + JS/CSS/images)
    const resp = await page.goto(fullUrl, { waitUntil: "load", timeout: 30000 });
    navStatus = resp ? resp.status() : 200;
    currentPhase = `Waiting for network & skeletons (${tracker.pendingRequests.size} pending)…`;
    await screencast.captureNow?.();
    pushLiveSnapshot(true);

    // 2. Wait until ALL in-flight network requests complete, network stays quiet (>=650ms),
    //    AND visible viewport loading skeletons / unresolved Next.js Suspense boundaries are gone!
    loadState = await waitForPageFullyLoaded(page, tracker, { quietMs: 650, maxWaitMs: 15000 });
    currentPhase = "Checking DOM, layout & capturing final screenshot…";
    await screencast.captureNow?.();
    pushLiveSnapshot(true);

    // 3. Retry layout evaluation once if client redirect navigated mid-evaluate
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        finalUrl = page.url();
        title = await page.title().catch(() => "");
        layout = await page.evaluate((origin) => {
          const de = document.documentElement;
          const bodyText = (document.body?.innerText || "").replace(/\s+/g, " ").trim();
          const h1 = document.querySelector("h1")?.textContent?.trim() || "";
          const headingAndTitle = `${h1} ${document.title || ""}`;
          const isSoft404 =
            /\b404\b|couldn['’]t find that page|page not found|seite nicht gefunden/i.test(headingAndTitle) ||
            /couldn['’]t find that page/i.test(bodyText.slice(0, 400));
          const hrefSet = new Set();
          for (const a of document.querySelectorAll("a[href]")) {
            const rawHref = a.getAttribute("href") || "";
            if (!rawHref || rawHref.startsWith("#") || rawHref.startsWith("mailto:") || rawHref.startsWith("tel:")) continue;
            try {
              const u = new URL(rawHref, origin);
              if (u.origin === origin) {
                hrefSet.add(u.pathname);
              }
            } catch {}
          }
          return {
            scrollWidth: de ? de.scrollWidth : 0,
            clientWidth: de ? de.clientWidth : window.innerWidth,
            hasHorizontalOverflow: Boolean(de && de.scrollWidth > de.clientWidth + 4),
            bodyTextLen: bodyText.length,
            bodyPreview: bodyText.slice(0, 260),
            heading: h1.slice(0, 120),
            isSoft404,
            links: [...hrefSet].slice(0, 250),
          };
        }, new URL(cleanBase).origin);
        discoveredLinks = Array.isArray(layout.links) ? layout.links : [];
        delete layout.links;
        break;
      } catch (evalErr) {
        const msg = String(evalErr?.message || evalErr);
        if (attempt < 1 && /Execution context was destroyed|Cannot find context|navigation/i.test(msg)) {
          await page.waitForLoadState("load", { timeout: 6000 }).catch(() => {});
          loadState = await waitForPageFullyLoaded(page, tracker, { quietMs: 500, maxWaitMs: 8000 });
          continue;
        }
        throw evalErr;
      }
    }

    if (screenshotsDir) {
      fs.mkdirSync(screenshotsDir, { recursive: true });
      screenshotFile = slugFileName(`${accountId}_${concretePath}`);
      await page.screenshot({ path: path.join(screenshotsDir, screenshotFile), fullPage: false, timeout: 6000 }).catch(() => {
        screenshotFile = null;
      });
    }
  } catch (err) {
    navError = String(err?.message || err).replace(/\x1b\[[0-9;]*m/g, "");
  } finally {
    await screencast.stop();

    networkRequests = tracker.entries;
    const sameOriginAppReqs = networkRequests.filter(
      (n) => n.same_origin && (n.resource_type === "document" || n.resource_type === "fetch" || n.resource_type === "xhr" || (n.status || 0) >= 400)
    );
    durationMs = Date.now() - started;
    const consoleErrorsRaw = consoleLogs.filter((c) => c.type === "error");
    runtimeWarningMap = new Map();
    hardPageErrors = partitionRuntimeWarnings("pageerror", pageErrors, (e) => e, runtimeWarningRules, runtimeWarningMap);
    const hardConsoleErrors = partitionRuntimeWarnings("console_error", consoleErrorsRaw, (e) => e.text, runtimeWarningRules, runtimeWarningMap);
    const runtimeWarningChecks = buildRuntimeWarningChecks(runtimeWarningMap, runtimeName);
    const serverErrors = sameOriginAppReqs.filter((n) => (n.status || 0) >= 500);
    failedApiCalls = sameOriginAppReqs.filter((n) => n.path.startsWith("/api/") && (n.status || 0) >= 500);

    checks = [];
    if (navError) {
      const unreachable = /ERR_CONNECTION_REFUSED|ECONNREFUSED|net::ERR_NAME_NOT_RESOLVED/i.test(navError);
      checks.push({
        label: "navigation",
        passed: false,
        detail: unreachable
          ? `App at ${cleanBase} is unreachable (${navError}). Start your dev server or check the base URL.`
          : `Navigation failed: ${navError}`,
      });
    } else {
      const isEmptyListFallback404 = Boolean(
        usedFallbackPlaceholder && (layout.isSoft404 || navStatus === 404)
      );
      const statusOk =
        isEmptyListFallback404 || (navStatus > 0 && navStatus < 400 && !layout.isSoft404);
      const effectiveConsoleErrors = isEmptyListFallback404
        ? hardConsoleErrors.filter(
            (e) => !/failed to load resource.*status of 404/i.test(String(e?.text || ""))
          )
        : hardConsoleErrors;
      checks.push({
        label: isEmptyListFallback404
          ? `No test entity (parent list empty)`
          : layout.isSoft404
            ? `Soft 404 (HTTP ${navStatus})`
            : `HTTP ${navStatus}`,
        passed: statusOk,
        warning: isEmptyListFallback404,
        warning_kind: isEmptyListFallback404 ? "empty_list" : undefined,
        detail: isEmptyListFallback404
          ? `Parent list currently has no entries — fallback "${concretePath}" returned HTTP ${navStatus} as expected ("${layout.heading || "Not Found"}"). Optionally configure a fixed ID via route_params or exclude via exclude_routes in yanluo.config.json.`
          : statusOk
            ? `${browserLabel} loaded ${finalUrl} with HTTP ${navStatus} (${durationMs}ms)`
            : layout.isSoft404
              ? `404 page rendered for ${finalUrl} ("${layout.heading || "Not Found"}")`
              : `Unexpected HTTP status ${navStatus} for ${fullUrl}`,
      });
      const networkFullySettled = loadState.pendingCount === 0 && loadState.activeLoadingIndicators === 0;
      checks.push({
        label: "Fully loaded (network & skeletons)",
        passed: networkFullySettled,
        detail: networkFullySettled
          ? `All ${loadState.totalTrackedRequests} network requests completed, 0 pending requests, 0 active loading skeletons`
          : [
              loadState.pendingCount > 0 ? `${loadState.pendingCount} pending requests (${loadState.pendingUrls.join(", ")})` : null,
              loadState.activeLoadingIndicators > 0
                ? loadState.stalled
                  ? `${loadState.activeLoadingIndicators} loading skeletons/spinners stalled (network & DOM unchanged for 2.4s)`
                  : `${loadState.activeLoadingIndicators} loading skeletons/spinners still active after ${loadState.waitMs}ms`
                : null,
            ]
              .filter(Boolean)
              .join(" · "),
      });
      checks.push({
        label: "No uncaught JS errors",
        passed: hardPageErrors.length === 0,
        detail: hardPageErrors.length === 0 ? "0 uncaught exceptions in browser" : hardPageErrors.join(" | "),
      });
      checks.push({
        label: "No console errors",
        passed: effectiveConsoleErrors.length === 0,
        detail:
          effectiveConsoleErrors.length === 0
            ? "0 console.error messages"
            : `${effectiveConsoleErrors.length} errors: ${effectiveConsoleErrors.slice(0, 2).map((e) => e.text).join(" | ")}`,
      });
      for (const rw of runtimeWarningChecks) {
        checks.push(rw);
      }
      checks.push({
        label: "No 5xx server responses",
        passed: serverErrors.length === 0,
        detail:
          serverErrors.length === 0
            ? `${networkRequests.length} requests checked, 0 server errors`
            : `${serverErrors.length}x 5xx: ${serverErrors.map((s) => `${s.method} ${s.path} (${s.status})`).join(", ")}`,
      });
      checks.push({
        label: "DOM & layout check",
        passed: layout.bodyTextLen > 0 && !layout.hasHorizontalOverflow,
        detail:
          layout.bodyTextLen === 0
            ? "Empty page content rendered"
            : layout.hasHorizontalOverflow
              ? `Horizontal overflow detected (${layout.scrollWidth}px > ${layout.clientWidth}px)`
              : `${viewport.width}×${viewport.height} · no overflow · ${layout.bodyTextLen} chars${layout.heading ? ` · "${layout.heading}"` : ""}`,
      });
    }

    hasWarning = checks.some((c) => c.warning);
    warningReasons = [
      checks.some((c) => c.warning_kind === "empty_list") ? "List empty" : null,
      runtimeWarningChecks.length > 0 ? `${runtimeName || "Runtime"} warning` : null,
    ].filter(Boolean);
    passed = checks.length > 0 && checks.every((c) => c.passed);

    // Save Playwright trace.zip automatically on failure; discard cleanly on pass
    if (ownsContext && tracingActive) {
      if (tracesDir && !passed) {
        try {
          fs.mkdirSync(tracesDir, { recursive: true });
          traceFile = slugFileName(`trace_${accountId}_${concretePath}`, ".zip");
          await context.tracing.stop({ path: path.join(tracesDir, traceFile) });
        } catch {
          traceFile = null;
        }
      } else {
        await context.tracing.stop().catch(() => {});
      }
    } else if (!ownsContext && chunkActive) {
      if (tracesDir && !passed) {
        try {
          fs.mkdirSync(tracesDir, { recursive: true });
          traceFile = slugFileName(`trace_${accountId}_${concretePath}`, ".zip");
          await context.tracing.stopChunk({ path: path.join(tracesDir, traceFile) });
        } catch {
          traceFile = null;
        }
      } else {
        await context.tracing.stopChunk().catch(() => {});
      }
    }

    await page.close().catch(() => {});
    if (ownsContext) {
      await context.close().catch(() => {});
    }
  }

  const screenshotUrl = screenshotFile ? `/api/browser-screenshot/${screenshotFile}` : null;
  const traceUrl = traceFile ? `/api/browser-trace/${traceFile}` : null;

  return {
    ok: !navError,
    passed,
    warning: hasWarning,
    warning_reasons: warningReasons,
    runtime_warnings: [...runtimeWarningMap.values()].map((w) => ({
      rule_id: w.rule.id,
      label: w.rule.label,
      reason: w.rule.reason,
      reference: w.rule.reference || null,
      count: w.messages.length,
      sample: w.messages[0],
    })),
    browser: browserLabel,
    account_id: accountId,
    url: fullUrl,
    final_url: finalUrl,
    route: concretePath,
    status: navStatus,
    title,
    duration_ms: durationMs,
    viewport,
    layout,
    checks,
    console_logs: consoleLogs.slice(0, 40),
    page_errors: hardPageErrors,
    network_requests: networkRequests.slice(0, 120),
    failed_api_calls: failedApiCalls,
    screenshot_file: screenshotFile,
    screenshot_url: screenshotUrl,
    trace_file: traceFile,
    trace_url: traceUrl,
    discovered_links: discoveredLinks,
    error: navError,
  };
}

async function resolvePlaywrightLocator(page, target, { strict = false } = {}) {
  const raw = String(target || "").trim();
  if (!raw) return page.locator("body").first();

  // Honor explicit Playwright disambiguators directly
  if (/>>\s*nth=|:nth-|:first-of-type|:last-of-type|>>\s*first\b|>>\s*last\b/i.test(raw)) {
    return page.locator(raw);
  }

  async function checkCandidate(loc, stageName) {
    const cnt = await loc.count().catch(() => 0);
    if (cnt === 1) return loc.first();
    if (cnt > 1) {
      if (strict) {
        throw new Error(
          `Ambiguous target "${raw}" matched ${cnt} elements (${stageName}) — use a unique data-testid, #id, or more specific label/selector (or append " >> nth=0")`
        );
      }
      return loc.first();
    }
    return null;
  }

  // 1. data-testid / id / data-slot match (common in @story specs like "dashboard-onboarded")
  let hit = await checkCandidate(page.getByTestId(raw), "data-testid");
  if (hit) return hit;

  if (/^[a-zA-Z0-9_-]+$/.test(raw)) {
    hit = await checkCandidate(
      page.locator(`#${raw}, [data-slot="${raw}"], [data-yanluo-slot="${raw}"]`),
      "id/data-slot"
    );
    if (hit) return hit;
  }

  // 2. Direct CSS selector (e.g. "input[name='quiz-answer']", "main", "button", "#id", ".cls")
  const looksLikeCss =
    /^[a-zA-Z0-9_-]+$/.test(raw) ||
    raw.includes("[") ||
    raw.startsWith("#") ||
    raw.startsWith(".") ||
    raw.includes(">") ||
    raw.includes(":");
  if (looksLikeCss) {
    let byCss = null;
    try {
      byCss = page.locator(raw);
    } catch {}
    if (byCss) {
      hit = await checkCandidate(byCss, "CSS selector");
      if (hit) return hit;
    }
  }

  // 3. Semantic ARIA / text fallback
  hit = await checkCandidate(page.getByRole("button", { name: raw }), 'role="button"');
  if (hit) return hit;
  hit = await checkCandidate(page.getByRole("link", { name: raw }), 'role="link"');
  if (hit) return hit;
  hit = await checkCandidate(page.getByLabel(raw), "label");
  if (hit) return hit;
  hit = await checkCandidate(page.getByPlaceholder(raw), "placeholder");
  if (hit) return hit;

  const byText = page.getByText(raw);
  hit = await checkCandidate(byText, "text");
  if (hit) return hit;
  return byText.first();
}

async function waitUntilCondition(checkFn, timeoutMs = 4000, intervalMs = 150) {
  const deadline = Date.now() + timeoutMs;
  let lastRes = await checkFn();
  while (!lastRes.ok && Date.now() < deadline) {
    await new Promise((r) => setTimeout(r, intervalMs));
    lastRes = await checkFn();
  }
  return lastRes;
}

async function executeSingleStoryStep(page, tracker, cleanBase, rawStep, vars, navState) {
  const step = interpolateStepObject(rawStep, vars);
  let ok = true;
  let detail = "";

  if (step.kind === "navigate") {
    const target = materializeBrowserRoute(step.route);
    const navResp = await page.goto(`${cleanBase}${target}`, { waitUntil: "load", timeout: 20000 });
    navState.status = navResp ? navResp.status() : 200;
    await waitForPageFullyLoaded(page, tracker, { quietMs: 500, maxWaitMs: 10000 });
    detail = `Navigated to ${target} (HTTP ${navState.status})`;
  } else if (step.kind === "set_locale") {
    const curPath = new URL(page.url()).pathname.replace(/^\/(en|de)(\/|$)/, `/${step.locale}$2`);
    await page.goto(`${cleanBase}${curPath}`, { waitUntil: "load", timeout: 20000 });
    await waitForPageFullyLoaded(page, tracker, { quietMs: 500, maxWaitMs: 8000 });
    detail = `Locale -> ${step.locale}`;
  } else if (step.kind === "fill") {
    const loc = await resolvePlaywrightLocator(page, step.target, { strict: true });
    await loc.fill(String(step.value), { timeout: 6000 });
    detail = `fill ${step.target} = "${step.value}"`;
  } else if (step.kind === "select") {
    const loc = await resolvePlaywrightLocator(page, step.target, { strict: true });
    await loc.selectOption(String(step.value), { timeout: 6000 });
    detail = `select ${step.target} = ${step.value}`;
  } else if (step.kind === "check") {
    const loc = await resolvePlaywrightLocator(page, step.target, { strict: true });
    if (step.checked) await loc.check({ timeout: 6000 });
    else await loc.uncheck({ timeout: 6000 });
    detail = `${step.checked ? "check" : "uncheck"} ${step.target}`;
  } else if (step.kind === "uncheck") {
    const loc = await resolvePlaywrightLocator(page, step.target, { strict: true });
    await loc.uncheck({ timeout: 6000 });
    detail = `uncheck ${step.target}`;
  } else if (step.kind === "click") {
    const prevUrl = page.url();
    const beforeReqs = tracker.getTotalTracked();
    const loc = await resolvePlaywrightLocator(page, step.target, { strict: true });
    await loc.click({ timeout: 6000 });
    await page.waitForTimeout(350);
    if (page.url() !== prevUrl || tracker.getTotalTracked() > beforeReqs) {
      await page.waitForLoadState("load", { timeout: 12000 }).catch(() => {});
      await waitForPageFullyLoaded(page, tracker, { quietMs: 500, maxWaitMs: 12000 });
    }
    detail = `click "${step.target}"`;
  } else if (step.kind === "submit") {
    await page.locator('button[type="submit"]').first().click({ timeout: 6000 });
    await page.waitForTimeout(350);
    await waitForPageFullyLoaded(page, tracker, { quietMs: 500, maxWaitMs: 12000 });
    detail = "Form submitted";
  } else if (step.kind === "wait_ms") {
    await page.waitForTimeout(Math.min(step.ms || 200, 3000));
    detail = `wait ${step.ms}ms`;
  } else if (step.kind === "mock_api") {
    const expectedMethod = step.method ? String(step.method).trim().toUpperCase() : "*";
    const expectedPath = String(step.path || "").trim();
    const mockStatus = Number(step.status || 200);
    const networkError = step.network_error ? String(step.network_error).trim() : null;
    let bodyStr = mockStatus === 204 ? "" : "{}";
    if (step.body_json !== undefined && step.body_json !== null && String(step.body_json).trim() !== "") {
      bodyStr =
        typeof step.body_json === "string"
          ? relaxJsObjectToJson(step.body_json)
          : JSON.stringify(step.body_json);
    }

    await page.route("**/*", async (route) => {
      const req = route.request();
      const methodMatches =
        !expectedMethod || expectedMethod === "*" || req.method().toUpperCase() === expectedMethod;
      let reqPath = req.url();
      try {
        const u = new URL(req.url());
        reqPath = u.pathname + u.search;
      } catch {}
      const pathMatches = /^https?:\/\//i.test(expectedPath)
        ? req.url() === expectedPath || req.url().startsWith(expectedPath)
        : apiPathMatches(reqPath, expectedPath);
      if (!methodMatches || !pathMatches) {
        await route.fallback();
        return;
      }
      if (networkError === "timeout") {
        await route.abort("timedout");
      } else if (networkError) {
        await route.abort("failed");
      } else {
        await route.fulfill({
          status: mockStatus,
          contentType: "application/json",
          body: bodyStr,
        });
      }
    });

    if (networkError === "timeout") {
      navState.mockedNetErrors?.add("ERR_TIMED_OUT");
    } else if (networkError) {
      navState.mockedNetErrors?.add("ERR_FAILED");
    } else if (mockStatus >= 400) {
      navState.mockedErrorStatuses?.add(mockStatus);
    }

    detail = networkError
      ? `Mocked ${expectedMethod} ${expectedPath} -> ${networkError}`
      : `Mocked ${expectedMethod} ${expectedPath} -> HTTP ${mockStatus}`;
  } else if (step.kind === "expect") {
    const a = step.assertion;
    if (a.check === "text") {
      const res = await waitUntilCondition(async () => {
        const txt = await page.evaluate(() => document.body?.innerText || "");
        const found = txt.toLowerCase().includes(String(a.text || "").toLowerCase());
        const pass = a.negated ? !found : found;
        return { ok: pass, found };
      }, 4000);
      ok = res.ok;
      detail = ok
        ? a.negated
          ? `Text "${a.text}" absent as expected`
          : `Text "${a.text}" found`
        : `Text "${a.text}" ${a.negated ? "unexpectedly found" : "not found"}`;
    } else if (a.check === "visible") {
      const res = await waitUntilCondition(async () => {
        const loc = await resolvePlaywrightLocator(page, a.target);
        const vis = await loc.isVisible().catch(() => false);
        return { ok: Boolean(a.expected) === vis, vis, loc };
      }, 4500);
      ok = res.ok;
      if (ok) {
        detail = `Element "${a.target}" is ${res.vis ? "visible" : "hidden"}`;
      } else if (Boolean(a.expected) && !res.vis) {
        const domCount = await res.loc.count().catch(() => 0);
        const isHiddenAttr =
          domCount > 0
            ? await res.loc
                .evaluate((el) => el.hasAttribute("hidden") || getComputedStyle(el).display === "none")
                .catch(() => false)
            : false;
        detail = isHiddenAttr
          ? `Expected "${a.target}" to be visible, element exists in DOM but is hidden (hidden / display:none)`
          : domCount > 0
            ? `Expected "${a.target}" to be visible, element is in DOM but has size 0×0 / invisible`
            : `Expected "${a.target}" to be visible, element not found in DOM`;
      } else {
        detail = `Expected "${a.target}" to be hidden, observed: visible`;
      }
    } else if (a.check === "disabled") {
      const loc = await resolvePlaywrightLocator(page, a.target);
      const dis = await loc.isDisabled().catch(() => false);
      ok = Boolean(a.expected) === dis;
      detail = `Element "${a.target}" is ${dis ? "disabled" : "enabled"}`;
    } else if (a.check === "route") {
      const res = await waitUntilCondition(async () => {
        const pNow = new URL(page.url()).pathname;
        const matched = matchAndCaptureRoute(pNow, a.path, materializeBrowserRoute);
        return { ok: matched.ok, pNow, captured: matched.captured };
      }, 6000);
      ok = res.ok;
      const capEntries = Object.entries(res.captured || {});
      for (const [k, v] of capEntries) {
        vars[k] = v;
      }
      const capSuffix = capEntries.length > 0 ? ` (saved: ${capEntries.map(([k, v]) => `${k}=${v}`).join(", ")})` : "";
      detail = ok
        ? `Route: ${res.pNow}${capSuffix}`
        : `Expected route "${a.path}", observed: ${res.pNow}`;
    } else if (a.check === "not_found") {
      const txt = await page.evaluate(() => document.body?.innerText || "");
      ok = navState.status === 404 || /\b404\b|not found/i.test(txt);
      detail = ok ? `404 Not Found confirmed` : `Expected 404, received HTTP ${navState.status}`;
    } else if (a.check === "api") {
      const expMethod = String(a.method || "GET").toUpperCase();
      const expPath = String(a.path || "");
      const expStatus = Number(a.status || 200);
      const needsSaveBody = Boolean(a.save_var && a.save_path);
      const res = await waitUntilCondition(async () => {
        const matching = tracker.entries.filter(
          (n) =>
            String(n.method || "").toUpperCase() === expMethod &&
            apiPathMatches(n.path, expPath)
        );
        const exactMatches = matching.filter((n) => Number(n.status) === expStatus);
        if (needsSaveBody) {
          let exact = null;
          for (let idx = exactMatches.length - 1; idx >= 0; idx--) {
            const cand = exactMatches[idx];
            if (tracker.getJsonBody(cand.id) !== undefined) {
              exact = cand;
              break;
            }
          }
          if (!exact && exactMatches.length > 0) {
            exact = exactMatches[exactMatches.length - 1];
          }
          if (!exact) {
            return { ok: false, matching, exact: null, body: undefined, bodyReady: false };
          }
          const body = tracker.getJsonBody(exact.id);
          const settled = tracker.isJsonSettled ? tracker.isJsonSettled(exact.id) : body !== undefined;
          if (body === undefined && !settled) {
            return { ok: false, matching, exact, body: undefined, bodyReady: false };
          }
          return { ok: true, matching, exact, body, bodyReady: true };
        }
        const exact = exactMatches[exactMatches.length - 1] || null;
        return { ok: Boolean(exact), matching, exact, body: undefined, bodyReady: true };
      }, 4500);
      if (!res.ok) {
        ok = false;
        if (res.exact && needsSaveBody && !res.bodyReady) {
          detail = `API ${expMethod} ${res.exact.path} -> HTTP ${res.exact.status}, timed out waiting for JSON response body`;
        } else {
          detail =
            res.matching.length > 0
              ? `API ${expMethod} ${expPath} returned HTTP ${res.matching.map((m) => m.status).join(", ")} instead of ${expStatus}`
              : `No browser request ${expMethod} ${expPath} observed`;
        }
      } else if (needsSaveBody) {
        const body = res.body !== undefined ? res.body : tracker.getJsonBody(res.exact.id);
        const extracted = getJsonByDotPath(body, a.save_path);
        if (extracted === undefined || extracted === null || extracted === "") {
          ok = false;
          detail = `API ${expMethod} ${res.exact.path} -> HTTP ${res.exact.status}, but field "${a.save_path}" for variable "${a.save_var}" not found in JSON response`;
        } else {
          vars[a.save_var] = String(extracted);
          ok = true;
          detail = `API ${expMethod} ${res.exact.path} -> HTTP ${res.exact.status} (saved: ${a.save_var}=${vars[a.save_var]})`;
        }
      } else {
        ok = true;
        detail = `API ${expMethod} ${res.exact.path} -> HTTP ${res.exact.status} (${res.exact.duration_ms || 0}ms)`;
      }
    } else {
      detail = `Check ${a.check} (sandbox-specific skipped)`;
    }
  } else {
    detail = `${step.kind} (sandbox-specific skipped)`;
  }

  return { ok, detail };
}

async function runStoryInBrowser(browser, {
  baseUrl,
  story,
  initialRoute = null,
  routeParams = {},
  discoveredRoutes = {},
  accountId = "guest",
  cookie = "",
  authHeaders = null,
  storageState = null,
  viewport = { width: 1280, height: 800 },
  screenshotsDir,
  tracesDir = null,
  hooks = null,
  projectRoot = null,
  browserLabel = "Chromium",
  liveStream = false,
  runId = "",
  runtimeWarningRules = [],
  runtimeName = "",
}) {
  const cleanBase = String(baseUrl || "http://localhost:3000").replace(/\/+$/, "");
  const initialPath = resolveInitialStoryRoute({
    initialRoute,
    story,
    routeParams,
    discoveredRoutes,
  });
  const fullUrl = initialPath.startsWith("http") ? initialPath : `${cleanBase}${initialPath}`;
  const started = Date.now();
  // Always use an isolated Playwright BrowserContext per story so concurrent stories
  // never mutate or corrupt each other's cookies, localStorage, or session state.
  const context = await createAuthContext(browser, {
    baseUrl: cleanBase,
    viewport,
    cookie,
    authHeaders,
    storageState,
  });
  let tracingActive = false;
  try {
    await context.tracing.start({ screenshots: true, snapshots: true, sources: false, title: story.title || story.id });
    tracingActive = true;
  } catch {}
  const page = await context.newPage();
  await isolateDevHmrSockets(page);

  const storyVars = Object.assign(Object.create(null), {
    run_id: `${Date.now().toString(36).slice(-5)}${Math.random().toString(36).slice(2, 5)}`,
    timestamp: String(Date.now()),
  });
  const consoleLogs = [];
  const pageErrors = [];
  const stepResults = [];
  const cleanupResults = [];
  let currentPhase = `Story: ${story.title}`;
  let lastLiveFrame = null;
  let lastFrameSeq = 0;
  let lastEmitAt = 0;

  let tracker = null;
  const pushLiveSnapshot = (force = false) => {
    if (!liveStream || !tracker) return;
    const now = Date.now();
    if (!force && now - lastEmitAt < 180) return;
    lastEmitAt = now;
    emitLive(true, {
      phase: currentPhase,
      url: page.url() || fullUrl,
      browser: browserLabel,
      elapsed_ms: now - started,
      live_frame_url: lastLiveFrame ? `/api/browser-screenshot/${lastLiveFrame}` : null,
      frame_seq: lastFrameSeq,
      pending_count: tracker.pendingRequests.size,
      total_requests: tracker.getTotalTracked(),
      network_requests: tracker.entries.slice(-100),
      console_logs: consoleLogs.slice(-40),
    });
  };

  tracker = createNetworkTracker(page, cleanBase, started, () => pushLiveSnapshot(false));
  const screencast = await startLiveScreencast(context, page, {
    enabled: liveStream,
    screenshotsDir,
    runId: runId || `${Date.now()}`,
    onFrame: ({ liveFile, frameSeq }) => {
      lastLiveFrame = liveFile;
      lastFrameSeq = frameSeq;
      pushLiveSnapshot(true);
    },
  });

  page.on("console", (msg) => {
    const type = msg.type();
    if (type === "error" || type === "warning" || type === "log") {
      consoleLogs.push({ type, text: msg.text().slice(0, 400) });
      pushLiveSnapshot(false);
    }
  });
  page.on("pageerror", (err) => {
    pageErrors.push(err?.message || String(err));
    pushLiveSnapshot(true);
  });

  const navState = {
    status: 0,
    mockedNetErrors: new Set(),
    mockedErrorStatuses: new Set(),
  };
  let navError = null;
  let beforeHookFailure = null;
  let finalUrl = fullUrl;
  let screenshotFile = null;
  let traceFile = null;
  let durationMs = 0;
  let runtimeWarningMap = new Map();
  let hardPageErrors = [];
  let checks = [];
  let hasWarning = false;
  let warningReasons = [];
  let passed = false;

  const hookTimeoutMs = Number(hooks?.timeout_ms) > 0 ? Number(hooks.timeout_ms) : 30000;
  const hookEnv = {
    YANLUO_STORY_ID: String(story?.id || ""),
    YANLUO_STORY_TITLE: String(story?.title || ""),
    YANLUO_BASE_URL: cleanBase,
  };

  try {
    pushLiveSnapshot(true);

    if (hooks?.before_story && String(hooks.before_story).trim()) {
      currentPhase = "Hook: before_story";
      pushLiveSnapshot(true);
      const hookRes = runStoryHook(projectRoot, "before_story", hooks.before_story, hookTimeoutMs, hookEnv);
      if (!hookRes.ok) {
        beforeHookFailure = {
          label: "before_story hook",
          passed: false,
          detail: hookRes.detail,
        };
      }
    }

    if (!beforeHookFailure) {
      const steps = Array.isArray(story.steps) ? story.steps : [];
      let stepIndex = 0;

      // Register leading mock_api steps BEFORE initial navigation so load-time API calls are intercepted
      while (stepIndex < steps.length && steps[stepIndex]?.kind === "mock_api") {
        const step = steps[stepIndex];
        currentPhase = `Step ${stepIndex + 1}/${steps.length}: ${step.kind}`;
        pushLiveSnapshot(true);
        let ok = true;
        let detail = "";
        try {
          const res = await executeSingleStoryStep(page, tracker, cleanBase, step, storyVars, navState);
          ok = res.ok;
          detail = res.detail;
        } catch (e) {
          ok = false;
          detail = String(e?.message || e).replace(/\x1b\[[0-9;]*m/g, "").split("\n")[0];
        }
        stepResults.push({ label: `${stepIndex + 1}. ${step.kind}`, passed: ok, detail });
        stepIndex++;
      }

      const startsWithNavigate = steps[stepIndex]?.kind === "navigate";
      if (!startsWithNavigate) {
        const resp = await page.goto(fullUrl, { waitUntil: "load", timeout: 30000 });
        navState.status = resp ? resp.status() : 200;
        await waitForPageFullyLoaded(page, tracker, { quietMs: 600, maxWaitMs: 12000 });
        await screencast.captureNow?.();
      }

      for (let i = stepIndex; i < steps.length; i++) {
        const step = steps[i];
        currentPhase = `Step ${i + 1}/${steps.length}: ${step.kind}`;
        pushLiveSnapshot(true);
        let ok = true;
        let detail = "";
        try {
          const res = await executeSingleStoryStep(page, tracker, cleanBase, step, storyVars, navState);
          ok = res.ok;
          detail = res.detail;
        } catch (e) {
          ok = false;
          detail = String(e?.message || e).replace(/\x1b\[[0-9;]*m/g, "").split("\n")[0];
        }
        stepResults.push({ label: `${i + 1}. ${step.kind}`, passed: ok, detail });
        await screencast.captureNow?.();
      }

      finalUrl = page.url();
      if (screenshotsDir) {
        fs.mkdirSync(screenshotsDir, { recursive: true });
        screenshotFile = slugFileName(`story_${story.id}`);
        await page.screenshot({ path: path.join(screenshotsDir, screenshotFile), fullPage: false, timeout: 6000 }).catch(() => {
          screenshotFile = null;
        });
      }
    }
  } catch (err) {
    navError = String(err?.message || err).replace(/\x1b\[[0-9;]*m/g, "");
  } finally {
    // Guaranteed @cleanup in finally block (also runs when steps fail!)
    if (!beforeHookFailure) {
      const cleanupList = Array.isArray(story.cleanup) ? story.cleanup : [];
      for (let ci = 0; ci < cleanupList.length; ci++) {
        const cl = cleanupList[ci];
        currentPhase = `Cleanup ${ci + 1}/${cleanupList.length}`;
        pushLiveSnapshot(true);
        if (cl.kind === "api") {
          const resolvedPath = interpolateStoryTemplate(cl.path || "", storyVars);
          const resolvedBody = cl.body_json ? interpolateStoryTemplate(cl.body_json, storyVars) : null;
          const unresolved = [
            ...findUnresolvedTemplates(resolvedPath),
            ...(resolvedBody ? findUnresolvedTemplates(resolvedBody) : []),
          ];
          if (unresolved.length > 0) {
            cleanupResults.push({
              label: `Cleanup ${ci + 1} (API)`,
              passed: true,
              detail: `Skipped — variable(s) ${unresolved.join(", ")} were not produced during the story run`,
            });
            continue;
          }
          const t0 = Date.now();
          try {
            const targetUrl = resolvedPath.startsWith("http")
              ? resolvedPath
              : `${cleanBase}${resolvedPath.startsWith("/") ? "" : "/"}${resolvedPath}`;
            const method = String(cl.method || "DELETE").toUpperCase();
            const hdrs = sameOrigin(targetUrl, cleanBase) ? { ...(authHeaders || {}) } : {};
            const fetchOpts = { method, headers: hdrs };
            if (resolvedBody) {
              hdrs["content-type"] = hdrs["content-type"] || "application/json";
              fetchOpts.data = resolvedBody;
            }
            const resp = await context.request.fetch(targetUrl, fetchOpts);
            const st = resp.status();
            const expStatus = cl.expected_status ? Number(cl.expected_status) : null;
            const ok = expStatus ? st === expStatus : st >= 200 && st < 300;
            cleanupResults.push({
              label: `Cleanup ${ci + 1} (API)`,
              passed: ok,
              detail: `${method} ${resolvedPath} -> HTTP ${st} (${Date.now() - t0}ms)${!ok && expStatus ? ` · expected ${expStatus}` : ""}`,
            });
          } catch (e) {
            cleanupResults.push({
              label: `Cleanup ${ci + 1} (API)`,
              passed: false,
              detail: `Cleanup failed: ${String(e?.message || e).split("\n")[0]}`,
            });
          }
        } else if (cl.kind === "ui" && cl.step) {
          const interpolated = interpolateStepObject(cl.step, storyVars);
          const unresolved = findUnresolvedTemplates(interpolated);
          if (unresolved.length > 0) {
            cleanupResults.push({
              label: `Cleanup ${ci + 1} (${cl.step.kind})`,
              passed: true,
              detail: `Skipped — variable(s) ${unresolved.join(", ")} not available`,
            });
            continue;
          }
          try {
            const res = await executeSingleStoryStep(page, tracker, cleanBase, interpolated, storyVars, navState);
            cleanupResults.push({
              label: `Cleanup ${ci + 1} (${cl.step.kind})`,
              passed: res.ok,
              detail: res.detail,
            });
          } catch (e) {
            cleanupResults.push({
              label: `Cleanup ${ci + 1} (${cl.step.kind})`,
              passed: false,
              detail: String(e?.message || e).replace(/\x1b\[[0-9;]*m/g, "").split("\n")[0],
            });
          }
          await screencast.captureNow?.();
        }
      }
    }

    // Always run after_story teardown hook in finally after @cleanup
    if (hooks?.after_story && String(hooks.after_story).trim()) {
      currentPhase = "Hook: after_story";
      pushLiveSnapshot(true);
      const afterRes = runStoryHook(projectRoot, "after_story", hooks.after_story, hookTimeoutMs, hookEnv);
      if (!afterRes.ok) {
        cleanupResults.push({
          label: "after_story hook",
          passed: false,
          detail: afterRes.detail,
        });
      }
    }

    await screencast.stop();

    const navStatus = navState.status;
    durationMs = Date.now() - started;
    const consoleErrorsRaw = consoleLogs.filter((c) => c.type === "error");
    runtimeWarningMap = new Map();
    hardPageErrors = partitionRuntimeWarnings("pageerror", pageErrors, (e) => e, runtimeWarningRules, runtimeWarningMap);
    const hardConsoleErrorsRaw = partitionRuntimeWarnings("console_error", consoleErrorsRaw, (e) => e.text, runtimeWarningRules, runtimeWarningMap);
    const hardConsoleErrors = hardConsoleErrorsRaw.filter((e) => {
      const txt = String(e?.text || "");
      if (!/^Failed to load resource:/i.test(txt)) return true;
      for (const netCode of navState.mockedNetErrors) {
        if (txt.includes(`net::${netCode}`)) return false;
      }
      for (const st of navState.mockedErrorStatuses) {
        if (new RegExp(`status of ${st}\\b`, "i").test(txt)) return false;
      }
      return true;
    });
    const runtimeWarningChecks = buildRuntimeWarningChecks(runtimeWarningMap, runtimeName);
    checks = beforeHookFailure
      ? [beforeHookFailure, ...cleanupResults]
      : navError
        ? [{ label: "navigation", passed: false, detail: navError }, ...cleanupResults]
        : [
            { label: `HTTP ${navStatus}`, passed: navStatus > 0 && navStatus < 400, detail: `Status ${navStatus} (${durationMs}ms)` },
            ...stepResults,
            ...cleanupResults,
            { label: "No uncaught JS errors", passed: hardPageErrors.length === 0, detail: hardPageErrors.length === 0 ? "0 errors" : hardPageErrors.join(" | ") },
            { label: "No console errors", passed: hardConsoleErrors.length === 0, detail: hardConsoleErrors.length === 0 ? "0 console.error" : hardConsoleErrors.slice(0, 2).map((e) => e.text).join(" | ") },
            ...runtimeWarningChecks,
          ];
    hasWarning = checks.some((c) => c.warning);
    warningReasons = runtimeWarningChecks.length > 0 ? [`${runtimeName || "Runtime"} warning`] : [];
    passed = checks.length > 0 && checks.every((c) => c.passed);

    // Save Playwright trace.zip automatically on failure; zero disk clutter on passing runs
    if (tracingActive) {
      if (tracesDir && !passed) {
        try {
          fs.mkdirSync(tracesDir, { recursive: true });
          traceFile = slugFileName(`trace_story_${story.id}`, ".zip");
          await context.tracing.stop({ path: path.join(tracesDir, traceFile) });
        } catch {
          traceFile = null;
        }
      } else {
        await context.tracing.stop().catch(() => {});
      }
    }

    await page.close().catch(() => {});
    await context.close().catch(() => {});
  }

  return {
    ok: !navError && !beforeHookFailure,
    passed,
    warning: hasWarning,
    warning_reasons: warningReasons,
    runtime_warnings: [...runtimeWarningMap.values()].map((w) => ({
      rule_id: w.rule.id,
      label: w.rule.label,
      reason: w.rule.reason,
      reference: w.rule.reference || null,
      count: w.messages.length,
      sample: w.messages[0],
    })),
    browser: browserLabel,
    account_id: accountId,
    url: fullUrl,
    final_url: finalUrl,
    route: initialPath,
    status: navState.status,
    title: story.title,
    duration_ms: durationMs,
    viewport,
    checks,
    console_logs: consoleLogs.slice(0, 40),
    page_errors: hardPageErrors,
    network_requests: tracker.entries.slice(0, 120),
    screenshot_file: screenshotFile,
    screenshot_url: screenshotFile ? `/api/browser-screenshot/${screenshotFile}` : null,
    trace_file: traceFile,
    trace_url: traceFile ? `/api/browser-trace/${traceFile}` : null,
    error: navError || beforeHookFailure?.detail || null,
  };
}

function isAuthedPath(routeOrFile) {
  const s = String(routeOrFile || "");
  return (
    s.includes("(authed)") ||
    s.includes("(studio)") ||
    s.includes("/admin") ||
    s.includes("/dashboard") ||
    s.includes("/decks") ||
    s.includes("/goals") ||
    s.includes("/profile") ||
    s.includes("/practice")
  );
}

function matchesRoutePattern(route, pattern) {
  const norm = (s) => {
    const noQ = String(s || "").split("?")[0].trim();
    const trimmed = noQ.replace(/\/+$/, "");
    if (!trimmed) return "/";
    return (trimmed.startsWith("/") ? trimmed : `/${trimmed}`).toLowerCase();
  };
  const patRaw = String(pattern || "").trim();
  if (!patRaw) return false;
  if (patRaw === "*" || patRaw === "**" || patRaw === "/*" || patRaw === "/**") return true;

  const r = norm(route);
  const p = norm(patRaw);
  if (r === p) return true;

  const rSegs = r.split("/").filter(Boolean);
  const pSegs = p.split("/").filter(Boolean);
  const isParam = (seg) => Boolean(parseDynamicSegment(seg));

  const matchSegs = (ri, pi) => {
    if (pi >= pSegs.length) return ri >= rSegs.length;
    const head = pSegs[pi];
    const headDyn = parseDynamicSegment(head);
    if (head === "**" || headDyn?.catchAll) {
      if (pi === pSegs.length - 1) {
        return headDyn && !headDyn.optional ? ri < rSegs.length : true;
      }
      const startSkip = headDyn && !headDyn.optional ? ri + 1 : ri;
      for (let skip = startSkip; skip <= rSegs.length; skip++) {
        if (matchSegs(skip, pi + 1)) return true;
      }
      return false;
    }
    if (headDyn?.optional && matchSegs(ri, pi + 1)) {
      return true;
    }
    if (head === "*" && pi === pSegs.length - 1) {
      return ri < rSegs.length;
    }
    if (ri >= rSegs.length) return false;
    if (head === "*" || isParam(head) || head === rSegs[ri]) {
      return matchSegs(ri + 1, pi + 1);
    }
    return false;
  };
  return matchSegs(0, 0);
}

function isRouteExcluded(route, patterns) {
  if (!Array.isArray(patterns) || patterns.length === 0) return false;
  return patterns.some((pat) => matchesRoutePattern(route, pat));
}

function accountAppliesToRoute(account, route) {
  if (!account) return true;
  const excludes = account.exclude_routes || account.ignore_routes || [];
  if (isRouteExcluded(route, excludes)) return false;
  const includes = account.include_routes || [];
  if (Array.isArray(includes) && includes.length > 0) {
    return includes.some((pat) => matchesRoutePattern(route, pat));
  }
  return true;
}

function selectSuiteTargets(manifest, browserCfg, filterOpts = null) {
  const scope = browserCfg?.scope || "all_pages";
  const includeStories = browserCfg?.include_stories !== false;
  const excludedRoutes = browserCfg?.exclude_routes || browserCfg?.ignore_routes || [];
  const onlyRoutes = Array.isArray(filterOpts?.onlyRoutes) ? filterOpts.onlyRoutes : [];
  const onlyStories = Array.isArray(filterOpts?.onlyStories) ? filterOpts.onlyStories : [];
  const hasTargetedFilter = onlyRoutes.length > 0 || onlyStories.length > 0;
  const routeFilterSet = new Set(onlyRoutes.map((s) => String(s).toLowerCase()));
  const storyFilterSet = new Set(onlyStories.map((s) => String(s).toLowerCase()));
  const routes = manifest.routes || [];
  const seen = new Set();
  const picked = [];

  // Prioritize key entry pages first so live progress shows core routes immediately
  const priorityOrder = (r) => {
    const p = r.route;
    const dynParams = extractDynamicParams(p);
    if (p === "/[lang]" || p === "/{lang}" || p === "/:lang" || p === "/") return 0;
    if (p.includes("/login")) return 1;
    if (p.includes("/dashboard") && !p.includes("/todos")) return 2;
    if (p.endsWith("/admin")) return 3;
    if (p.endsWith("/decks") || p.endsWith("/goals") || p.endsWith("/profile")) return 4;
    if (p.endsWith("/pricing") || p.endsWith("/blog") || p.endsWith("/dictionary") || p.endsWith("/resources")) return 5;
    if (p.includes("/admin/") && dynParams.length === 0) return 6;
    if (dynParams.length <= 1) return 7;
    return 10;
  };

  const sorted = [...routes]
    .filter((r) => !extractDynamicParams(r.route).some((d) => d.catchAll))
    .sort((a, b) => priorityOrder(a) - priorityOrder(b) || a.route.localeCompare(b.route));

  for (const r of sorted) {
    if (hasTargetedFilter) {
      if (
        !routeFilterSet.has(String(r.route || "").toLowerCase()) &&
        !routeFilterSet.has(String(r.file_path || "").toLowerCase())
      ) {
        continue;
      }
    } else if (isRouteExcluded(r.route, excludedRoutes)) {
      continue;
    }
    const concrete = materializeBrowserRoute(r.route);
    if (seen.has(concrete)) continue;
    seen.add(concrete);
    const isAuthed = isAuthedPath(r.file_path) || isAuthedPath(concrete);
    picked.push({ kind: "page", route: r.route, concrete, file_path: r.file_path, isAuthed });
    if (!hasTargetedFilter && scope === "smoke" && picked.length >= 10) break;
  }

  if (includeStories || onlyStories.length > 0) {
    const liveStories = (manifest.stories || []).filter((s) => s.target_kind === "page");
    for (const s of liveStories) {
      if (hasTargetedFilter && !storyFilterSet.has(String(s.id || "").toLowerCase())) {
        continue;
      }
      const concrete = materializeBrowserRoute(s.target);
      const role = s.role ? String(s.role).trim() : null;
      const isAuthed = role
        ? !isGuestRoleName(role)
        : isAuthedPath(s.target_file) || isAuthedPath(concrete);
      picked.push({
        kind: "story",
        story: s,
        route: s.target,
        concrete,
        file_path: s.target_file || s.target,
        isAuthed,
        requestedRole: role,
      });
    }
  }

  return picked;
}

async function resolveSuiteAuthHeaders(projectRoot, manifest, baseUrl, preSuppliedSessions) {
  const cfg = manifest.config || {};
  const authConfig = cfg.plugins?.auth || {
    plugin: "cookie-login",
    base_url: baseUrl,
    sign_in_path: "/api/auth/sign-in/email",
    session_path: "/api/auth/get-session",
  };
  const accounts = (cfg.accounts || []).filter((a) => a.enabled !== false && a.auth !== "none" && !isGuestRoleName(a.role));
  const authPlugin = getAuthPlugin(authConfig.plugin);
  const byAccount = new Map();
  const failuresByAccount = new Map();

  for (const acc of accounts) {
    if (preSuppliedSessions?.[acc.id]?.headers || preSuppliedSessions?.[acc.id]?.storage_state) {
      byAccount.set(acc.id, {
        account: acc,
        headers: preSuppliedSessions[acc.id].headers || null,
        storageState: preSuppliedSessions[acc.id].storage_state || null,
      });
      continue;
    }
    const envRes = resolveAccountEnvCredentials(projectRoot, acc);
    if (!envRes.configured || !envRes.credentials) {
      failuresByAccount.set(acc.id, {
        account: acc,
        reason: `missing .env variable(s): ${envRes.missingEnvs.join(", ")}`,
      });
      continue;
    }
    if (!authPlugin) {
      failuresByAccount.set(acc.id, {
        account: acc,
        reason: `auth plugin "${authConfig.plugin}" not found`,
      });
      continue;
    }
    const loginRes = await authPlugin.login({ baseUrl, authConfig, credentials: envRes.credentials });
    if (loginRes.ok) {
      const headers = loginRes.headers || (loginRes.cookie ? { cookie: loginRes.cookie } : {});
      byAccount.set(acc.id, { account: acc, headers, storageState: loginRes.storageState || null });
    } else {
      failuresByAccount.set(acc.id, {
        account: acc,
        reason: loginRes.error || "login failed",
      });
    }
  }

  for (const [id, sess] of Object.entries(preSuppliedSessions || {})) {
    if ((sess?.headers || sess?.storage_state) && !byAccount.has(id)) {
      const cfgAcc = (cfg.accounts || []).find((a) => a.id === id) || { id, role: sess.role || id, label: id };
      if (!isGuestRoleName(cfgAcc.role) || !isGuestRoleName(id)) {
        byAccount.set(id, {
          account: cfgAcc,
          headers: sess.headers || null,
          storageState: sess.storage_state || null,
        });
      }
    }
  }

  return { byAccount, failuresByAccount };
}

async function main() {
  const args = parseArgs(process.argv);
  if (args.listBrowsers) {
    process.stdout.write(JSON.stringify({ browsers: listBrowserAdapters() }));
    return;
  }
  if (args.singleStdin) {
    args.singleJson = (await readStdinUtf8()).trim();
  } else if (args.liveSessionsStdin) {
    args.liveSessionsJson = (await readStdinUtf8()).trim();
  }
  if (!args.manifest) {
    throw new Error("Usage: node verify-browser.mjs --manifest <path> [--screenshots-dir <dir>] [--single <json>] [--list-browsers] [--stream-progress]");
  }
  const manifest = JSON.parse(fs.readFileSync(args.manifest, "utf8"));
  const projectRoot = path.resolve(manifest.root_dir || ".");
  const browserCfg = (manifest.config?.plugins?.engines || []).find(
    (e) => e.kind === "browser"
  );
  const defaultBaseUrl = (browserCfg?.base_url || manifest.config?.plugins?.auth?.base_url || "http://localhost:3000").replace(/\/+$/, "");
  const defaultHeaded = browserCfg?.mode === "headed";
  const configuredBrowsers =
    Array.isArray(browserCfg?.browsers) && browserCfg.browsers.length > 0
      ? [...new Set(browserCfg.browsers.map(normalizeBrowserId))]
      : ["chromium"];
  const runtimeWarningRules = (manifest.runtime?.warning_rules || []).filter((r) => r && r.enabled !== false);
  const runtimeName = manifest.runtime?.name || "";
  const hooks = manifest?.config?.hooks || {};
  const tracesDir = args.tracesDir || null;

  // Mode 1: Single interactive Browser run from Workbench (supports Chromium, Firefox & WebKit/Safari!)
  if (args.singleJson) {
    const req = JSON.parse(args.singleJson);
    const headed = req.headed !== undefined ? Boolean(req.headed) : defaultHeaded;
    const viewport = req.viewport || (req.device === "mobile" ? { width: 390, height: 844 } : { width: 1280, height: 800 });
    const baseUrl = (req.base_url || defaultBaseUrl).replace(/\/+$/, "");
    const browserId = normalizeBrowserId(req.browser || configuredBrowsers[0] || "chromium");

    const { browser, label } = await launchBrowserById(browserId, { headed });
    try {
      let out;
      if (req.story_id) {
        const story = (manifest.stories || []).find((s) => s.id === req.story_id);
        if (!story) throw new Error(`User story "${req.story_id}" not found`);
        const cachedDiscovered = loadDiscoveredRoutes(args.cache);
        const routeParams = browserCfg?.route_params || {};
        const requestedRole = story.role ? String(story.role).trim() : null;
        let selectedAccountId = req.account_id || "guest";
        let selectedCookie = req.cookie || "";
        let selectedAuthHeaders = req.auth_headers || null;
        let selectedStorageState = req.storage_state || null;
        let authFailureError = null;

        if (requestedRole) {
          if (isGuestRoleName(requestedRole)) {
            selectedAccountId = "guest";
            selectedCookie = "";
            selectedAuthHeaders = null;
            selectedStorageState = null;
          } else {
            const hasProvidedAuth = Boolean(
              String(selectedCookie || "").trim() ||
                (selectedAuthHeaders && Object.keys(selectedAuthHeaders).length > 0) ||
                selectedStorageState
            );
            const reqAccIdLow = String(req.account_id || "").trim().toLowerCase();
            const reqRoleLow = requestedRole.toLowerCase();
            const cfgAcc = (manifest.config?.accounts || []).find(
              (a) => String(a.id || "").trim().toLowerCase() === reqAccIdLow
            );
            const providedMatchesRole =
              hasProvidedAuth &&
              (reqAccIdLow === reqRoleLow ||
                String(cfgAcc?.role || "").trim().toLowerCase() === reqRoleLow);

            if (!providedMatchesRole) {
              const preSupplied = req.live_sessions || (args.liveSessionsJson ? JSON.parse(args.liveSessionsJson) : {});
              const { byAccount, failuresByAccount } = await resolveSuiteAuthHeaders(
                projectRoot,
                manifest,
                baseUrl,
                preSupplied
              );
              const authCheck = resolveStoryAuthForRole(requestedRole, byAccount, failuresByAccount);
              if (!authCheck.ok) {
                authFailureError = authCheck.error;
              } else if (authCheck.session) {
                selectedAccountId = authCheck.session.account.id;
                selectedCookie = "";
                selectedAuthHeaders = authCheck.session.headers || null;
                selectedStorageState = authCheck.session.storageState || null;
              }
            }
          }
        }

        if (authFailureError) {
          const initialPath = resolveInitialStoryRoute({
            initialRoute: req.route || null,
            story,
            routeParams,
            discoveredRoutes: cachedDiscovered,
          });
          const fullUrl = initialPath.startsWith("http") ? initialPath : `${baseUrl}${initialPath}`;
          out = {
            ok: false,
            passed: false,
            warning: false,
            warning_reasons: [],
            runtime_warnings: [],
            browser: label,
            account_id: requestedRole || selectedAccountId,
            url: fullUrl,
            final_url: fullUrl,
            route: initialPath,
            status: 0,
            title: story.title,
            duration_ms: 0,
            viewport,
            checks: [{ label: `auth (@as ${requestedRole})`, passed: false, detail: authFailureError }],
            console_logs: [],
            page_errors: [],
            network_requests: [],
            screenshot_file: null,
            screenshot_url: null,
            trace_file: null,
            trace_url: null,
            error: authFailureError,
          };
        } else {
          out = await runStoryInBrowser(browser, {
            baseUrl,
            story,
            initialRoute: req.route || null,
            routeParams,
            discoveredRoutes: cachedDiscovered,
            accountId: selectedAccountId,
            cookie: selectedCookie,
            authHeaders: selectedAuthHeaders,
            storageState: selectedStorageState,
            viewport,
            screenshotsDir: args.screenshotsDir,
            tracesDir,
            hooks,
            projectRoot,
            browserLabel: label,
            liveStream: args.liveStream,
            runId: args.runId || "",
            runtimeWarningRules,
            runtimeName,
          });
        }
      } else {
        out = await runPageCheckInBrowser(browser, {
          baseUrl,
          route: req.route || "/",
          accountId: req.account_id || "guest",
          cookie: req.cookie || "",
          authHeaders: req.auth_headers || null,
          viewport,
          screenshotsDir: args.screenshotsDir,
          tracesDir,
          browserLabel: label,
          liveStream: args.liveStream,
          runId: args.runId || "",
          runtimeWarningRules,
          runtimeName,
        });
      }
      out.browser_id = browserId;
      process.stdout.write(JSON.stringify(out));
    } finally {
      await browser.close().catch(() => {});
    }
    return;
  }

  // Mode 2: 2-Phase Parallel Multi-Browser Suite Verification (Chromium, Firefox, WebKit/Safari)
  const filterOpts = {
    onlyRoutes: args.onlyRoutesJson ? JSON.parse(args.onlyRoutesJson) : [],
    onlyStories: args.onlyStoriesJson ? JSON.parse(args.onlyStoriesJson) : [],
  };
  const targets = selectSuiteTargets(manifest, browserCfg, filterOpts);
  const preSupplied = args.liveSessionsJson ? JSON.parse(args.liveSessionsJson) : {};
  const { byAccount: authByAccount, failuresByAccount } = await resolveSuiteAuthHeaders(
    projectRoot,
    manifest,
    defaultBaseUrl,
    preSupplied
  );
  const primaryAuth = [...authByAccount.values()].find((v) => String(v.account.role || "").toLowerCase() === "admin") || [...authByAccount.values()][0] || null;

  const allFinalResults = [];
  const totalSuiteWork = targets.length * configuredBrowsers.length;
  let doneCount = 0;

  const staticConcreteSet = new Set(
    (manifest.routes || [])
      .filter((r) => !hasDynamicEntityParam(r.route))
      .map((r) => materializeBrowserRoute(r.route).replace(/\/+$/, "") || "/")
  );
  const configRouteParams = browserCfg?.route_params || {};
  const discoveredRouteMap = loadDiscoveredRoutes(args.cache);
  const collectedLinks = new Set();

  for (const browserId of configuredBrowsers) {
    const { browser, label: browserLabel, shortName: browserShort } = await launchBrowserById(browserId, {
      headed: defaultHeaded,
    });
    const perBrowserResults = new Array(targets.length);
    const idSuffix = configuredBrowsers.length > 1 && browserId !== "chromium" ? `::${browserId}` : "";

    const cfgConc = Number(browserCfg?.concurrency || 4);
    const concurrency = Math.min(Math.max(1, Math.min(6, cfgConc)), Math.max(1, targets.length));

    // Dedicated BrowserContext pool per parallel worker so Playwright tracing chunks never collide!
    const createdWorkerContexts = [];
    const makeWorkerSlot = () => {
      let guestHolder = null;
      let authHolder = null;
      return {
        async getContext(useAuth) {
          if (useAuth && primaryAuth) {
            if (!authHolder) {
              const ctx = await createAuthContext(browser, {
                baseUrl: defaultBaseUrl,
                viewport: { width: 1280, height: 800 },
                authHeaders: primaryAuth.headers,
                storageState: primaryAuth.storageState || null,
              });
              let tracingStarted = false;
              try {
                await ctx.tracing.start({ screenshots: true, snapshots: true, sources: false });
                tracingStarted = true;
              } catch {}
              authHolder = { context: ctx, tracingStarted };
              createdWorkerContexts.push(authHolder);
            }
            return authHolder;
          }
          if (!guestHolder) {
            const ctx = await createAuthContext(browser, {
              baseUrl: defaultBaseUrl,
              viewport: { width: 1280, height: 800 },
            });
            let tracingStarted = false;
            try {
              await ctx.tracing.start({ screenshots: true, snapshots: true, sources: false });
              tracingStarted = true;
            } catch {}
            guestHolder = { context: ctx, tracingStarted };
            createdWorkerContexts.push(guestHolder);
          }
          return guestHolder;
        },
      };
    };
    const workerSlots = Array.from({ length: concurrency }, () => makeWorkerSlot());

    const runTargetAtIndex = async (idx, workerSlot) => {
      const t = targets[idx];
      let r;

      if (t.kind === "story") {
        let storyAccountId = "guest";
        let storyAuthHeaders = null;
        let storyStorageState = null;
        let authError = null;

        if (t.requestedRole) {
          const authCheck = resolveStoryAuthForRole(t.requestedRole, authByAccount, failuresByAccount);
          if (!authCheck.ok) {
            authError = authCheck.error;
          } else if (authCheck.mode === "authenticated" && authCheck.session) {
            storyAccountId = authCheck.session.account.id;
            storyAuthHeaders = authCheck.session.headers || null;
            storyStorageState = authCheck.session.storageState || null;
          }
        } else if (t.isAuthed && primaryAuth && accountAppliesToRoute(primaryAuth.account, t.route)) {
          storyAccountId = primaryAuth.account.id;
          storyAuthHeaders = primaryAuth.headers || null;
          storyStorageState = primaryAuth.storageState || null;
        }

        if (authError) {
          const resolvedInitial = resolveInitialStoryRoute({
            initialRoute: t.concrete,
            story: t.story,
            routeParams: configRouteParams,
            discoveredRoutes: discoveredRouteMap,
          });
          const fullUrl = resolvedInitial.startsWith("http") ? resolvedInitial : `${defaultBaseUrl}${resolvedInitial}`;
          r = {
            ok: false,
            passed: false,
            warning: false,
            warning_reasons: [],
            runtime_warnings: [],
            browser: browserLabel,
            account_id: t.requestedRole || storyAccountId,
            url: fullUrl,
            final_url: fullUrl,
            route: resolvedInitial,
            status: 0,
            title: t.story.title,
            duration_ms: 0,
            viewport: { width: 1280, height: 800 },
            checks: [{ label: `auth (@as ${t.requestedRole})`, passed: false, detail: authError }],
            console_logs: [],
            page_errors: [],
            network_requests: [],
            screenshot_file: null,
            screenshot_url: null,
            trace_file: null,
            trace_url: null,
            error: authError,
          };
        } else {
          // Each story runs in its own isolated BrowserContext (never sharing worker page contexts)
          r = await runStoryInBrowser(browser, {
            baseUrl: defaultBaseUrl,
            story: t.story,
            initialRoute: t.concrete,
            routeParams: configRouteParams,
            discoveredRoutes: discoveredRouteMap,
            accountId: storyAccountId,
            authHeaders: storyAuthHeaders,
            storageState: storyStorageState,
            viewport: { width: 1280, height: 800 },
            screenshotsDir: args.screenshotsDir,
            tracesDir,
            hooks,
            projectRoot,
            browserLabel,
            runtimeWarningRules,
            runtimeName,
          });
        }
      } else {
        const useAuth = Boolean(
          t.isAuthed &&
            primaryAuth &&
            accountAppliesToRoute(primaryAuth.account, t.route)
        );
        const accountId = useAuth ? primaryAuth.account.id : "guest";
        const authHeaders = useAuth ? primaryAuth.headers : null;
        const ctxHolder = await workerSlot.getContext(useAuth);

        r = await runPageCheckInBrowser(browser, {
          baseUrl: defaultBaseUrl,
          route: t.concrete,
          accountId,
          authHeaders,
          viewport: { width: 1280, height: 800 },
          screenshotsDir: args.screenshotsDir,
          tracesDir,
          browserLabel,
          sharedContext: ctxHolder.context,
          chunkTracing: ctxHolder.tracingStarted,
          usedFallbackPlaceholder: Boolean(t.usedFallbackPlaceholder),
          runtimeWarningRules,
          runtimeName,
        });
      }

      if (Array.isArray(r.discovered_links)) {
        for (const lnk of r.discovered_links) collectedLinks.add(lnk);
      }

      const warnLabel = (r.warning_reasons && r.warning_reasons.length > 0)
        ? r.warning_reasons.join(", ")
        : "Warning";
      const branchRes = {
        scenario_id:
          t.kind === "story"
            ? `browser_story::${t.story.id}${idSuffix}`
            : `browser::${t.concrete}::${r.account_id}${idSuffix}`,
        component: t.kind === "story" ? `▶ ${t.story.title}` : `${t.concrete}`,
        outcome:
          t.kind === "story"
            ? r.warning
              ? `E2E Story · ${browserShort} (${r.account_id} · ⚠ ${warnLabel})`
              : `E2E Story · ${browserShort} (${r.account_id})`
            : r.warning
              ? `${browserShort} (${r.account_id} · ⚠ ${warnLabel})`
              : t.resolvedFromDiscovery
                ? `${browserShort} (${r.account_id} · real ID)`
                : `${browserShort} (${r.account_id})`,
        passed: r.passed,
        blame: r.passed ? null : "BROWSER_DEFECT",
        duration_ms: r.duration_ms,
        checks: r.checks.map(({ label, passed, detail }) => ({ label, passed, detail })),
        observed: {
          route: t.file_path,
          slots: {},
          body_text: r.layout?.bodyPreview || null,
          error_text: r.error || (r.page_errors?.[0] ?? null),
          called_effects: [],
          navigation_events: [r.final_url],
          uncaught_error: r.page_errors?.length ? r.page_errors.join("; ") : null,
          sync_submitting: false,
          final_submitting: false,
        },
        trace: [
          {
            at_ms: r.duration_ms,
            phase: "async",
            kind: "browser_run",
            message: `${browserLabel} · ${r.final_url} -> HTTP ${r.status} (${r.duration_ms}ms)`,
            data: {
              kind: t.kind,
              story_id: t.story?.id || null,
              route_pattern: t.route,
              resolved_url: t.concrete,
              resolved_from_discovery: Boolean(t.resolvedFromDiscovery),
              warning: Boolean(r.warning),
              browser: browserLabel,
              browser_id: browserId,
              url: r.url,
              final_url: r.final_url,
              status: r.status,
              account_id: r.account_id,
              viewport: r.viewport,
              layout: r.layout || null,
              screenshot_file: r.screenshot_file,
              screenshot_url: r.screenshot_url,
              trace_file: r.trace_file || null,
              trace_url: r.trace_url || null,
              console_logs: r.console_logs,
              network_requests: r.network_requests,
            },
          },
        ],
      };
      perBrowserResults[idx] = branchRes;
      doneCount++;
      emitProgress(args.streamProgress, {
        phase: "browser",
        done: doneCount,
        total: totalSuiteWork,
        result: branchRes,
      });
    };

    try {
      const runBatch = async (indices) => {
        if (indices.length === 0) return;
        let cursor = 0;
        const wCount = Math.min(concurrency, indices.length);
        async function worker(workerIdx) {
          const slot = workerSlots[workerIdx];
          while (true) {
            const pos = cursor++;
            if (pos >= indices.length) break;
            await runTargetAtIndex(indices[pos], slot);
          }
        }
        await Promise.all(Array.from({ length: wCount }, (_, wIdx) => worker(wIdx)));
      };

      const phase1Indices = [];
      const phase2Indices = [];
      for (let i = 0; i < targets.length; i++) {
        const t = targets[i];
        if (t.kind === "page" && !hasDynamicEntityParam(t.route)) {
          phase1Indices.push(i);
        } else {
          phase2Indices.push(i);
        }
      }

      await runBatch(phase1Indices);

      const discoveredSlugByDomain = new Map();
      for (const idx of phase2Indices) {
        const t = targets[idx];
        if (t.kind !== "page") continue;
        if (configRouteParams[t.route]) {
          t.concrete = configRouteParams[t.route];
          t.resolvedFromDiscovery = true;
          t.usedFallbackPlaceholder = false;
          discoveredRouteMap[t.route] = t.concrete;
          continue;
        }
        let matched = null;
        for (const href of collectedLinks) {
          const m = matchHrefToRoutePattern(href, t.route, staticConcreteSet);
          if (m) {
            matched = m;
            break;
          }
        }
        if (matched) {
          t.concrete = matched.concrete;
          t.resolvedFromDiscovery = true;
          t.usedFallbackPlaceholder = false;
          discoveredRouteMap[t.route] = matched.concrete;
          if (matched.params?.slug) {
            for (const seg of t.route.split("/").filter((s) => s && !parseDynamicSegment(s))) {
              if (!discoveredSlugByDomain.has(seg)) discoveredSlugByDomain.set(seg, matched.params.slug);
            }
          }
        }
      }

      for (const idx of phase2Indices) {
        const t = targets[idx];
        if (t.kind !== "page" || t.resolvedFromDiscovery) continue;
        if (extractDynamicParams(t.route).some((d) => d.name.toLowerCase() === "slug")) {
          for (const seg of t.route.split("/").filter((s) => s && !parseDynamicSegment(s))) {
            if (discoveredSlugByDomain.has(seg)) {
              const realSlug = discoveredSlugByDomain.get(seg);
              const replacedRoute = t.route
                .split("/")
                .map((part) => (parseDynamicSegment(part)?.name.toLowerCase() === "slug" ? realSlug : part))
                .join("/");
              t.concrete = materializeBrowserRoute(replacedRoute);
              t.resolvedFromDiscovery = true;
              t.usedFallbackPlaceholder = false;
              discoveredRouteMap[t.route] = t.concrete;
              break;
            }
          }
        }
        if (!t.resolvedFromDiscovery && discoveredRouteMap[t.route]) {
          t.concrete = discoveredRouteMap[t.route];
          t.resolvedFromDiscovery = true;
          t.usedFallbackPlaceholder = false;
        } else if (!t.resolvedFromDiscovery && isDbEntityParamRoute(t.route)) {
          t.usedFallbackPlaceholder = true;
        }
      }

      saveDiscoveredRoutes(args.cache, discoveredRouteMap);

      for (const idx of phase2Indices) {
        const t = targets[idx];
        if (t.kind !== "story") continue;
        if (configRouteParams[t.route]) {
          t.concrete = configRouteParams[t.route];
        } else if (discoveredRouteMap[t.route]) {
          t.concrete = discoveredRouteMap[t.route];
        }
      }

      await runBatch(phase2Indices);
    } finally {
      for (const holder of createdWorkerContexts) {
        if (holder.tracingStarted) {
          await holder.context.tracing.stop().catch(() => {});
        }
        await holder.context.close().catch(() => {});
      }
      await browser.close().catch(() => {});
    }

    for (const r of perBrowserResults) {
      if (r) allFinalResults.push(r);
    }
  }

  const passedCount = allFinalResults.filter((r) => r.passed).length;
  const report = {
    driver: "yanluo-browser-driver",
    passed: allFinalResults.length > 0 && passedCount === allFinalResults.length,
    total_branches: allFinalResults.length,
    passed_branches: passedCount,
    failed_branches: allFinalResults.length - passedCount,
    results: allFinalResults,
  };
  process.stdout.write(JSON.stringify(report));
}

export {
  apiPathMatches,
  extractDynamicParams,
  hasDynamicEntityParam,
  hasUnresolvedRoutePattern,
  isDbEntityParamRoute,
  isGuestRoleName,
  matchHrefToRoutePattern,
  matchesRoutePattern,
  materializeBrowserRoute,
  parseArgs,
  parseDynamicSegment,
  relaxJsObjectToJson,
  resolveInitialStoryRoute,
  resolvePlaywrightLocator,
  resolveStoryAuthForRole,
  runStoryHook,
};

function isMainModule(metaUrl) {
  if (!process.argv[1]) return false;
  try {
    const a = fs.realpathSync(path.resolve(process.argv[1]));
    const b = fs.realpathSync(fileURLToPath(metaUrl));
    return process.platform === "win32" ? a.toLowerCase() === b.toLowerCase() : a === b;
  } catch {
    const a = path.resolve(process.argv[1]);
    const b = fileURLToPath(metaUrl);
    return process.platform === "win32" ? a.toLowerCase() === b.toLowerCase() : a === b;
  }
}

if (isMainModule(import.meta.url)) {
  main().catch((err) => {
    process.stderr.write((err?.stack || String(err)) + "\n");
    process.exit(1);
  });
}
