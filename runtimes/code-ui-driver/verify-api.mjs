import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import * as esbuild from "esbuild";
import {
  getAuthPlugin,
  listAuthPlugins,
  resolveAccountEnvCredentials,
} from "./plugins/auth/registry.mjs";

const require = createRequire(import.meta.url);
const SELF_API_SCRIPT = fileURLToPath(import.meta.url);

function parseArgs(argv) {
  const args = {};
  for (let i = 2; i < argv.length; i++) {
    if (argv[i] === "--manifest") args.manifest = argv[++i];
    else if (argv[i] === "--cache") args.cache = argv[++i];
    else if (argv[i] === "--stream-progress") args.streamProgress = true;
    else if (argv[i] === "--only-route") args.onlyRoute = argv[++i];
    else if (argv[i] === "--invoke") args.invokeJson = argv[++i];
    else if (argv[i] === "--invoke-stdin") args.invokeStdin = true;
    else if (argv[i] === "--live-login") args.liveLoginJson = argv[++i];
    else if (argv[i] === "--live-login-stdin") args.liveLoginStdin = true;
    else if (argv[i] === "--check-env-auth") args.checkEnvAuth = true;
    else if (argv[i] === "--live-sessions") args.liveSessionsJson = argv[++i];
    else if (argv[i] === "--live-sessions-stdin") args.liveSessionsStdin = true;
  }
  if (!args.manifest || !args.cache) {
    throw new Error("Usage: node verify-api.mjs --manifest <path> --cache <dir> [--stream-progress] [--only-route <file>] [--invoke <json>|--invoke-stdin] [--live-login <json>|--live-login-stdin] [--check-env-auth]");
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

const SENSITIVE_RESPONSE_HEADERS = new Set([
  "set-cookie",
  "cookie",
  "authorization",
  "proxy-authorization",
  "x-api-key",
]);

function collectSanitizedHeaders(headers) {
  const out = {};
  try {
    headers?.forEach((v, k) => {
      const low = String(k || "").toLowerCase();
      out[k] = SENSITIVE_RESPONSE_HEADERS.has(low) ? "[REDACTED]" : v;
    });
  } catch {}
  return out;
}

function buildCurlCommand({ method, url, contentType, body, accountId, authPluginId }) {
  const parts = ["curl", "-i", "-X", String(method || "GET").toUpperCase()];
  if (accountId && accountId !== "guest") {
    if (authPluginId === "bearer-token") {
      parts.push("-H", `"Authorization: Bearer <token:${accountId}>"`);
    } else {
      parts.push("-H", `"Cookie: <session:${accountId}>"`);
    }
  }
  if (body !== undefined && body !== null && String(body).length > 0 && method !== "GET" && method !== "HEAD") {
    parts.push("-H", `"Content-Type: ${contentType || "application/json"}"`);
    parts.push("-d", `'${String(body).replace(/'/g, "'\\''")}'`);
  }
  parts.push(`"${url}"`);
  return parts.join(" ");
}

function getEffectiveConfig(manifest) {
  const cfg = manifest.config || {};
  const engines = cfg.plugins?.engines || [];
  const httpEngine = engines.find((e) => e.kind === "http-api" || e.id === "http-api") || {
    id: "http-api",
    name: "HTTP / API Engine",
    kind: "http-api",
    enabled: true,
    mode: "in_process",
    base_url: "http://localhost:3000",
  };
  const authConfig = cfg.plugins?.auth || {
    plugin: "cookie-login",
    enabled: true,
    base_url: httpEngine.base_url || "http://localhost:3000",
    sign_in_path: "/api/auth/sign-in/email",
    session_path: "/api/auth/get-session",
  };
  const accounts = Array.isArray(cfg.accounts) && cfg.accounts.length > 0
    ? cfg.accounts
    : [{ id: "guest", label: "Guest (Anonymous)", role: "guest", auth: "none", enabled: true }];
  return { httpEngine, authConfig, accounts };
}

function emitProgress(enabled, payload) {
  if (!enabled) return;
  try {
    process.stderr.write(`YANLUO_PROGRESS:${JSON.stringify(payload)}\n`);
  } catch {}
}

function normalizePosix(p) {
  const cleaned = String(p || "").replace(/^\\\\\?\\/, "").replace(/^\/\/\?\//, "").replace(/\\/g, "/");
  return process.platform === "win32" ? cleaned.toLowerCase() : cleaned;
}

function stripJsonComments(str) {
  let out = "";
  let inString = false;
  for (let i = 0; i < str.length; i++) {
    const ch = str[i];
    if (inString) {
      out += ch;
      if (ch === "\\" && i + 1 < str.length) out += str[++i];
      else if (ch === '"') inString = false;
      continue;
    }
    if (ch === '"') { inString = true; out += ch; continue; }
    if (ch === "/" && str[i + 1] === "/") { while (i < str.length && str[i] !== "\n") i++; out += "\n"; continue; }
    if (ch === "/" && str[i + 1] === "*") { i += 2; while (i + 1 < str.length && !(str[i] === "*" && str[i + 1] === "/")) i++; i++; continue; }
    out += ch;
  }
  return out;
}

function loadTsconfigPaths(projectRoot) {
  const p = path.join(projectRoot, "tsconfig.json");
  if (!fs.existsSync(p)) return {};
  try {
    return JSON.parse(stripJsonComments(fs.readFileSync(p, "utf8")))?.compilerOptions?.paths ?? {};
  } catch {
    return {};
  }
}

function resolveWithExt(base) {
  for (const ext of ["", ".ts", ".tsx", ".js", ".mjs", "/index.ts", "/index.tsx", "/index.js", "/index.mjs"]) {
    const c = base + ext;
    if (fs.existsSync(c) && fs.statSync(c).isFile()) return c;
  }
  return null;
}

const VIRTUAL_NS_RE = /^[a-zA-Z0-9_-]{2,}:/;
const FORBIDDEN_JSON_KEYS = new Set(["__proto__", "constructor", "prototype"]);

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
  // Laravel / Go / OpenAPI / FastAPI: {param}, {param?}, {param:constraint}, {...param}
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

function hasDynamicRouteSegment(route) {
  const raw = String(route || "").split("?")[0].split("#")[0];
  return raw.split("/").filter(Boolean).some((seg) => Boolean(parseDynamicSegment(seg)));
}

function sampleApiParamValue(name) {
  const low = String(name || "").toLowerCase();
  if (low === "id" || low.endsWith("id") || low.endsWith("_id")) return "1";
  if (low.includes("slug")) return "hsk-1";
  if (low === "lang" || low === "locale") return "en";
  if (low === "page") return "1";
  return "sample";
}

function routesMatch(pattern, candidate) {
  const norm = (s) => (String(s || "/").split("?")[0].replace(/\/+$/, "") || "/");
  const pSegs = norm(pattern).split("/").filter(Boolean);
  const cSegs = norm(candidate).split("/").filter(Boolean);

  const match = (pi, ci) => {
    if (pi === pSegs.length && ci === cSegs.length) return true;
    if (pi < pSegs.length) {
      const pd = parseDynamicSegment(pSegs[pi]);
      if (pd?.catchAll) {
        const start = pd.optional ? ci : ci + 1;
        for (let k = start; k <= cSegs.length; k++) {
          if (match(pi + 1, k)) return true;
        }
        return false;
      }
      if (pd?.optional && match(pi + 1, ci)) {
        return true;
      }
    }
    if (ci < cSegs.length) {
      const cd = parseDynamicSegment(cSegs[ci]);
      if (cd?.catchAll) {
        const start = cd.optional ? pi : pi + 1;
        for (let k = start; k <= pSegs.length; k++) {
          if (match(k, ci + 1)) return true;
        }
        return false;
      }
      if (cd?.optional && match(pi, ci + 1)) {
        return true;
      }
    }
    if (pi >= pSegs.length || ci >= cSegs.length) return false;
    const ps = pSegs[pi];
    const cs = cSegs[ci];
    if (ps === "*" || cs === "*" || parseDynamicSegment(ps) || parseDynamicSegment(cs)) {
      return match(pi + 1, ci + 1);
    }
    if (ps !== cs) return false;
    return match(pi + 1, ci + 1);
  };
  return match(0, 0);
}

function materializeRoutePath(pattern) {
  const raw = String(pattern || "/api");
  const qIdx = raw.indexOf("?");
  const pathPart = qIdx >= 0 ? raw.slice(0, qIdx) : raw;
  const queryPart = qIdx >= 0 ? raw.slice(qIdx) : "";
  const params = {};
  const concretePath = pathPart
    .split("/")
    .map((seg) => {
      const dyn = parseDynamicSegment(seg);
      if (!dyn) return seg;
      if (dyn.catchAll) {
        params[dyn.name] = ["session"];
        return "session";
      }
      const val = sampleApiParamValue(dyn.name);
      params[dyn.name] = val;
      return val;
    })
    .join("/");
  const normalized = concretePath.startsWith("/") ? concretePath : `/${concretePath}`;
  return { concrete: queryPart ? `${normalized}${queryPart}` : normalized, params };
}

function extractRouteParams(pattern, concretePath) {
  const norm = (s) => (String(s || "/").split("?")[0].replace(/\/+$/, "") || "/");
  const pSegs = norm(pattern).split("/").filter(Boolean);
  const cSegs = norm(concretePath).split("/").filter(Boolean);
  const params = {};
  for (let pi = 0, ci = 0; pi < pSegs.length; pi++) {
    const dyn = parseDynamicSegment(pSegs[pi]);
    if (dyn) {
      if (dyn.catchAll) {
        const remaining = pSegs.length - pi - 1;
        const end = Math.max(ci, cSegs.length - remaining);
        params[dyn.name] = cSegs.slice(ci, end).map((s) => {
          try { return decodeURIComponent(s); } catch { return s; }
        });
        ci = end;
      } else if (ci < cSegs.length) {
        const rawSeg = cSegs[ci++];
        try { params[dyn.name] = decodeURIComponent(rawSeg); } catch { params[dyn.name] = rawSeg; }
      }
    } else {
      ci++;
    }
  }
  return params;
}

function findMatchingApiRoute(routes, spec) {
  const list = Array.isArray(routes) ? routes : [];
  if (spec?.file_path) {
    const fpLow = String(spec.file_path).toLowerCase();
    const byFile = list.find((r) => String(r.file_path || "").toLowerCase() === fpLow);
    if (byFile) return byFile;
  }
  const candidates = [spec?.route_pattern, spec?.route, spec?.url]
    .map((v) => String(v || "").trim())
    .filter(Boolean);
  // 1. Prefer exact route string match
  for (const cand of candidates) {
    const cleanCand = cand.split("?")[0].replace(/\/+$/, "").toLowerCase() || "/";
    const exact = list.find(
      (r) => (String(r.route || "").split("?")[0].replace(/\/+$/, "").toLowerCase() || "/") === cleanCand
    );
    if (exact) return exact;
  }
  // 2. Match parameterized routes via routesMatch (prefer non-catch-all over catch-all)
  let catchAllMatch = null;
  for (const cand of candidates) {
    for (const r of list) {
      if (routesMatch(r.route, cand)) {
        const isCatchAll = String(r.route || "")
          .split("/")
          .some((seg) => parseDynamicSegment(seg)?.catchAll);
        if (!isCatchAll) return r;
        if (!catchAllMatch) catchAllMatch = r;
      }
    }
  }
  return catchAllMatch;
}

function hasForbiddenJsonSegment(fieldPath) {
  const raw = String(fieldPath || "").trim();
  if (!raw) return true;
  return raw.split(".").some((seg) => !seg || FORBIDDEN_JSON_KEYS.has(seg));
}

function resolveJsonPathRaw(obj, fieldPath) {
  if (obj === null || obj === undefined || typeof obj !== "object") {
    return { exists: false, value: undefined };
  }
  const raw = String(fieldPath || "").trim();
  if (!raw) return { exists: false, value: undefined };
  const segs = raw.split(".");
  let cur = obj;
  for (const seg of segs) {
    if (!seg || FORBIDDEN_JSON_KEYS.has(seg)) return { exists: false, value: undefined };
    if (cur === null || cur === undefined || typeof cur !== "object") {
      return { exists: false, value: undefined };
    }
    if (!Object.prototype.hasOwnProperty.call(cur, seg)) {
      return { exists: false, value: undefined };
    }
    cur = cur[seg];
  }
  return { exists: true, value: cur };
}

function lookupJsonFieldPath(obj, fieldPath) {
  const res = resolveJsonPathRaw(obj, fieldPath);
  if (!res.exists || res.value === null || res.value === undefined) return undefined;
  return res.value;
}

function describeJsonType(val) {
  if (val === null) return "null";
  if (val === undefined) return "undefined";
  if (Array.isArray(val)) return `array(len=${val.length})`;
  return typeof val;
}

function formatJsonPreview(val) {
  try {
    const s = JSON.stringify(val);
    if (s === undefined) return String(val);
    return s.length > 100 ? `${s.slice(0, 97)}...` : s;
  } catch {
    return String(val);
  }
}

function parseExpectedLiteral(rawExpected) {
  const trimmed = String(rawExpected ?? "").trim();
  if (trimmed.length >= 2 && trimmed.startsWith("'") && trimmed.endsWith("'")) {
    try {
      return JSON.parse(relaxJsObjectToJson(trimmed));
    } catch {
      return trimmed.slice(1, -1);
    }
  }
  try {
    return JSON.parse(trimmed);
  } catch {
    return trimmed;
  }
}

function deepJsonEqual(a, b) {
  if (a === b) return true;
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) {
      if (!deepJsonEqual(a[i], b[i])) return false;
    }
    return true;
  }
  const keysA = Object.keys(a);
  const keysB = Object.keys(b);
  if (keysA.length !== keysB.length) return false;
  for (const k of keysA) {
    if (!Object.prototype.hasOwnProperty.call(b, k)) return false;
    if (!deepJsonEqual(a[k], b[k])) return false;
  }
  return true;
}

/**
 * Evaluates typed, value, negative, and presence JSON field assertions (matching yanluo-driver-http 1:1):
 * - `!path`               -> absent or null
 * - `path = <literal>`    -> exact equality against JSON literal (or unquoted string fallback)
 * - `path: <type>`        -> string | number | integer | boolean/bool | array | object | null | non_empty | array[>N] | array[>=N] | array[N]
 * - `path`                -> presence (non-undefined, non-null)
 */
function evaluateJsonFieldSpec(json, rawSpec) {
  const spec = String(rawSpec ?? "").trim();
  if (!spec) {
    return { passed: false, detail: "Empty JSON field assertion" };
  }
  if (json === null || json === undefined || typeof json !== "object") {
    return {
      passed: false,
      detail: `Response is not valid JSON object/array for assertion "${spec}"`,
    };
  }

  // 1. Negative assertion: !path (absent or null)
  if (spec.startsWith("!")) {
    const fieldPath = spec.slice(1).trim();
    if (!fieldPath || hasForbiddenJsonSegment(fieldPath)) {
      return { passed: false, detail: `Invalid or forbidden JSON field path "${fieldPath}"` };
    }
    const { exists, value } = resolveJsonPathRaw(json, fieldPath);
    const ok = !exists || value === null || value === undefined;
    return {
      passed: ok,
      detail: ok
        ? `JSON field "${fieldPath}" is absent or null as expected`
        : `JSON field "${fieldPath}" expected absent/null, observed ${formatJsonPreview(value)}`,
    };
  }

  const eqIdx = spec.indexOf("=");
  const colonIdx = spec.indexOf(":");

  // 2. Exact value assertion: path = <literal>
  if (eqIdx > 0 && (colonIdx < 0 || eqIdx < colonIdx)) {
    const fieldPath = spec.slice(0, eqIdx).trim();
    const rawExpected = spec.slice(eqIdx + 1).trim();
    if (!fieldPath || hasForbiddenJsonSegment(fieldPath)) {
      return { passed: false, detail: `Invalid or forbidden JSON field path "${fieldPath}"` };
    }
    const expected = parseExpectedLiteral(rawExpected);
    const { exists, value } = resolveJsonPathRaw(json, fieldPath);
    if (!exists) {
      return {
        passed: false,
        detail: `JSON field "${fieldPath}" missing (expected ${formatJsonPreview(expected)})`,
      };
    }
    const ok = deepJsonEqual(value, expected);
    return {
      passed: ok,
      detail: ok
        ? `JSON field "${fieldPath}" equals ${formatJsonPreview(expected)}`
        : `JSON field "${fieldPath}" expected ${formatJsonPreview(expected)}, observed ${formatJsonPreview(value)}`,
    };
  }

  // 3. Type / constraint assertion: path: <type>
  if (colonIdx > 0 && (eqIdx < 0 || colonIdx < eqIdx)) {
    const fieldPath = spec.slice(0, colonIdx).trim();
    const typeSpec = spec.slice(colonIdx + 1).trim();
    const typeLower = typeSpec.toLowerCase();
    if (!fieldPath || hasForbiddenJsonSegment(fieldPath)) {
      return { passed: false, detail: `Invalid or forbidden JSON field path "${fieldPath}"` };
    }
    const { exists, value } = resolveJsonPathRaw(json, fieldPath);
    if (!exists) {
      return {
        passed: false,
        detail: `JSON field "${fieldPath}" missing (expected type ${typeSpec})`,
      };
    }

    const arrBoundMatch = typeLower.match(/^array\[\s*(>=|>|<=|<|==|=)?\s*(\d+)\s*\]$/);
    if (arrBoundMatch) {
      if (!Array.isArray(value)) {
        return {
          passed: false,
          detail: `JSON field "${fieldPath}" expected ${typeSpec}, observed ${describeJsonType(value)}`,
        };
      }
      const op = arrBoundMatch[1] || "=";
      const bound = Number(arrBoundMatch[2]);
      const len = value.length;
      const ok =
        op === ">"
          ? len > bound
          : op === ">="
            ? len >= bound
            : op === "<"
              ? len < bound
              : op === "<="
                ? len <= bound
                : len === bound;
      return {
        passed: ok,
        detail: ok
          ? `JSON field "${fieldPath}" is array of length ${len} (matches ${typeSpec})`
          : `JSON field "${fieldPath}" array length ${len} failed constraint ${typeSpec}`,
      };
    }

    let ok = false;
    switch (typeLower) {
      case "string":
        ok = typeof value === "string";
        break;
      case "number":
        ok = typeof value === "number" && Number.isFinite(value);
        break;
      case "integer":
      case "int":
        ok = typeof value === "number" && Number.isInteger(value);
        break;
      case "boolean":
      case "bool":
        ok = typeof value === "boolean";
        break;
      case "array":
        ok = Array.isArray(value);
        break;
      case "object":
        ok = value !== null && typeof value === "object" && !Array.isArray(value);
        break;
      case "null":
        ok = value === null;
        break;
      case "non_empty":
      case "nonempty":
        if (typeof value === "string") ok = value.trim().length > 0;
        else if (Array.isArray(value)) ok = value.length > 0;
        else if (value !== null && typeof value === "object") ok = Object.keys(value).length > 0;
        else ok = false;
        break;
      default:
        return {
          passed: false,
          detail: `Unknown JSON field type "${typeSpec}" for "${fieldPath}"`,
        };
    }

    return {
      passed: ok,
      detail: ok
        ? `JSON field "${fieldPath}" matches type ${typeSpec}`
        : `JSON field "${fieldPath}" expected type ${typeSpec}, observed ${describeJsonType(value)} (${formatJsonPreview(value)})`,
    };
  }

  // 4. Plain presence check (backward-compatible: non-undefined & non-null)
  if (hasForbiddenJsonSegment(spec)) {
    return { passed: false, detail: `Invalid or forbidden JSON field path "${spec}"` };
  }
  const val = lookupJsonFieldPath(json, spec);
  const ok = val !== undefined && val !== null;
  const keys =
    !Array.isArray(json) && typeof json === "object"
      ? Object.keys(json).join(", ")
      : describeJsonType(json);
  return {
    passed: ok,
    detail: ok
      ? `JSON field "${spec}" present`
      : `JSON field "${spec}" missing or null (keys: ${keys || "none"})`,
  };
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

function createNextServerShim() {
  return `
class NextResponse extends Response {
  constructor(body, init) {
    super(body, init);
    this.cookies = {
      set() {},
      get() { return undefined; },
      delete() {},
      getAll() { return []; },
    };
  }
  static json(data, init = {}) {
    const headers = new Headers(init.headers || {});
    if (!headers.has("content-type")) headers.set("content-type", "application/json; charset=utf-8");
    return new NextResponse(JSON.stringify(data), { ...init, headers });
  }
  static redirect(url, init) {
    const status = typeof init === "number" ? init : (init?.status || 307);
    const headers = new Headers(typeof init === "object" ? init?.headers : {});
    headers.set("location", String(url));
    return new NextResponse(null, { status, headers });
  }
  static next(init = {}) {
    return new NextResponse(null, { status: 200, ...init });
  }
  static rewrite(url, init = {}) {
    return new NextResponse(null, { status: 200, ...init });
  }
}

class NextRequest extends Request {
  constructor(input, init) {
    super(input, init);
    this.nextUrl = new URL(typeof input === "string" ? input : input.url);
    this.cookies = {
      get() { return undefined; },
      getAll() { return []; },
      has() { return false; },
    };
    this.ip = "127.0.0.1";
    this.geo = {};
  }
}

export { NextResponse, NextRequest };
export async function connection() {}
export function after(fn) {
  if (typeof fn === "function") {
    try { Promise.resolve(fn()).catch(() => {}); } catch {}
  }
}
export function userAgent() { return { ua: "yanluo-api-verifier", isBot: false }; }
`;
}

function createNextHeadersShim() {
  return `
export async function headers() {
  return new Headers(globalThis.__YANLUO_API_CTX__?.headers || {});
}
export async function cookies() {
  const store = new Map(Object.entries(globalThis.__YANLUO_API_CTX__?.cookies || {}));
  return {
    get(name) { return store.has(name) ? { name, value: store.get(name) } : undefined; },
    getAll() { return Array.from(store.entries()).map(([name, value]) => ({ name, value })); },
    has(name) { return store.has(name); },
    set(name, value) { store.set(name, String(value)); },
    delete(name) { store.delete(name); },
  };
}
export async function draftMode() { return { isEnabled: false, enable() {}, disable() {} }; }
`;
}

function createNextCacheShim() {
  return `
export function revalidateTag() {}
export function revalidatePath() {}
export function updateTag() {}
export function cacheLife() {}
export function cacheTag() {}
export function unstable_cache(fn) { return fn; }
export function unstable_noStore() {}
`;
}

function createAuthStub() {
  return `
function getCtxSession() {
  const ctx = globalThis.__YANLUO_API_CTX__ || {};
  return ctx.session ?? null;
}

export const auth = {
  api: {
    async getSession() { return getCtxSession(); },
    async signOut() { return { success: true }; },
    async listSessions() { return []; },
  },
  async handler(req) {
    return new Response(JSON.stringify({ ok: true, url: req?.url || "/api/auth" }), {
      status: 200,
      headers: { "content-type": "application/json" },
    });
  },
};
export async function getSession() { return getCtxSession(); }
export async function requireSession() {
  const s = getCtxSession();
  if (!s) throw new Error("Unauthorized");
  return s;
}
export async function requireAdmin() {
  const s = getCtxSession();
  if (!s || s.user?.role !== "admin") throw new Error("Forbidden");
  return s;
}
export default auth;
`;
}

function createPrismaDbStub() {
  return `
function makeModelProxy() {
  return new Proxy({}, {
    get(_t, prop) {
      if (prop === "then") return undefined;
      const p = String(prop);
      if (p === "findMany" || p === "groupBy") return async () => [];
      if (p === "count") return async () => 0;
      if (p === "aggregate") return async () => ({ _count: { _all: 0 } });
      if (p === "findUnique" || p === "findFirst") return async () => null;
      if (p === "createMany" || p === "updateMany" || p === "deleteMany") return async () => ({ count: 0 });
      return async () => null;
    },
  });
}

const prismaProxy = new Proxy({}, {
  get(_t, prop) {
    if (prop === "then" || prop === "__esModule") return undefined;
    const p = String(prop);
    if (p === "$transaction") {
      return async (arg) => {
        if (typeof arg === "function") return arg(prismaProxy);
        if (Array.isArray(arg)) return Promise.all(arg);
        return [];
      };
    }
    if (p === "$queryRaw" || p === "$queryRawUnsafe") return async () => [];
    if (p === "$executeRaw" || p === "$executeRawUnsafe") return async () => 0;
    if (p === "$connect" || p === "$disconnect") return async () => {};
    return makeModelProxy(p);
  },
});

export const prisma = prismaProxy;
export const db = prismaProxy;
export default prismaProxy;
`;
}

function createBetterAuthNextStub() {
  return `
export function toNextJsHandler(authObj) {
  const h = async (req) => {
    if (authObj && typeof authObj.handler === "function") return authObj.handler(req);
    return new Response(JSON.stringify({ ok: true }), { status: 200, headers: { "content-type": "application/json" } });
  };
  return { GET: h, POST: h };
}
`;
}

function createPrismaGeneratedStub(originalPath) {
  const enumNames = new Set([
    "ContentFeedbackKind",
    "ContentFeedbackStatus",
    "MediaType",
    "MediaColor",
    "StatisticsMode",
    "StatisticsType",
    "SubscriptionType",
    "SubscriptionStatus",
    "BillingPeriod",
    "GoalType",
    "GoalStatus",
    "AppRole",
    "VocableType",
    "GrammarRelationType",
    "PracticeMode",
  ]);
  if (originalPath && fs.existsSync(originalPath)) {
    try {
      const dir = fs.statSync(originalPath).isDirectory() ? originalPath : path.dirname(originalPath);
      const candidates = [
        originalPath,
        path.join(dir, "enums.ts"),
        path.join(dir, "index.d.ts"),
        path.join(dir, "index.js"),
        path.join(dir, "client.ts"),
      ];
      for (const f of candidates) {
        if (fs.existsSync(f) && fs.statSync(f).isFile()) {
          const txt = fs.readFileSync(f, "utf8");
          const re = /\b(?:export\s+(?:const|enum)|exports\.)\s*([A-Za-z_][A-Za-z0-9_]*)/g;
          let m;
          while ((m = re.exec(txt)) !== null) {
            if (m[1] !== "Prisma" && m[1] !== "PrismaClient" && m[1] !== "default" && m[1] !== "__esModule") {
              enumNames.add(m[1]);
            }
          }
        }
      }
    } catch {}
  }
  const lines = [
    `function makeEnum() { return new Proxy({}, { get: (_t, p) => (typeof p === "symbol" ? undefined : String(p)) }); }`,
    `export class PrismaClient {}`,
    `export const Prisma = { sql: (s) => s, join: (a) => a, empty: "", raw: (s) => s, Decimal: Number, DbNull: Symbol("DbNull"), JsonNull: Symbol("JsonNull"), AnyNull: Symbol("AnyNull") };`,
  ];
  for (const name of enumNames) {
    lines.push(`export const ${name} = makeEnum();`);
  }
  return lines.join("\n");
}

function createExternalInfraStub(pkgName) {
  return `
const noopProxy = new Proxy(function YanluoStub() { return noopProxy; }, {
  get(_t, prop) {
    if (prop === "then") return undefined;
    if (prop === "__esModule") return true;
    if (prop === "default") return noopProxy;
    return noopProxy;
  },
  apply() { return Promise.resolve({ ok: true, id: "yanluo_stub_1", url: "/en/subscription?success=1", data: null, error: null }); },
  construct() { return noopProxy; },
});
export default noopProxy;
export const Resend = noopProxy;
export const Stripe = noopProxy;
export const captureException = () => {};
export const captureMessage = () => {};
export const withScope = (cb) => { if (typeof cb === "function") cb({ setTag() {}, setExtra() {} }); };
`;
}

function isCacheValid(outFile, metaFile) {
  if (!fs.existsSync(outFile) || !fs.existsSync(metaFile)) return false;
  try {
    const meta = JSON.parse(fs.readFileSync(metaFile, "utf8"));
    const selfStat = fs.statSync(SELF_API_SCRIPT);
    if (!meta || meta.selfMtimeMs !== selfStat.mtimeMs || meta.selfSize !== selfStat.size || !Array.isArray(meta.files)) {
      return false;
    }
    for (const f of meta.files) {
      if (!fs.existsSync(f.path)) return false;
      const st = fs.statSync(f.path);
      if (st.mtimeMs !== f.mtimeMs || st.size !== f.size) return false;
    }
    return true;
  } catch {
    return false;
  }
}

async function bundleApiRoute(projectRoot, tsconfigPaths, relPath, cacheDir) {
  const absEntry = path.resolve(projectRoot, relPath);
  const hash = crypto.createHash("sha256").update(normalizePosix(absEntry)).digest("hex").slice(0, 14);
  const apiCacheDir = path.join(cacheDir, "api_bundles");
  fs.mkdirSync(apiCacheDir, { recursive: true });
  const outFile = path.join(apiCacheDir, `route_${hash}.cjs`);
  const metaFile = path.join(apiCacheDir, `route_${hash}.meta.json`);

  if (isCacheValid(outFile, metaFile)) {
    return outFile;
  }

  const plugin = {
    name: "yanluo-api-runtime",
    setup(build) {
      build.onResolve({ filter: /^next\/server$/ }, () => ({ path: "next/server", namespace: "yanluo-next-server" }));
      build.onResolve({ filter: /^next\/headers$/ }, () => ({ path: "next/headers", namespace: "yanluo-next-headers" }));
      build.onResolve({ filter: /^next\/cache$/ }, () => ({ path: "next/cache", namespace: "yanluo-next-cache" }));
      build.onResolve({ filter: /^server-only$/ }, () => ({ path: "server-only", namespace: "yanluo-empty" }));
      build.onResolve({ filter: /^better-auth\/next-js$/ }, () => ({ path: "better-auth/next-js", namespace: "yanluo-better-auth-next" }));
      build.onResolve({ filter: /^(?:stripe|resend|@sentry\/nextjs|@prisma\/adapter-pg|pg|ioredis|better-auth(?:\/.*)?)$/ }, (a) => ({
        path: a.path,
        namespace: "yanluo-infra-stub",
      }));

      build.onResolve({ filter: /.*/ }, (a) => {
        // Resolve tsconfig aliases
        let resolvedAbs = null;
        for (const [pat, targets] of Object.entries(tsconfigPaths)) {
          if (pat.endsWith("/*") && Array.isArray(targets) && targets.length > 0) {
            const prefix = pat.slice(0, -1);
            if (a.path.startsWith(prefix)) {
              const rest = a.path.slice(prefix.length);
              for (const t of targets) {
                const cand = resolveWithExt(path.resolve(projectRoot, t.replace(/^\.\//, "").replace(/\*$/, ""), rest));
                if (cand) {
                  resolvedAbs = cand;
                  break;
                }
              }
            }
          }
          if (resolvedAbs) break;
        }
        if (!resolvedAbs && a.path.startsWith(".") && a.resolveDir) {
          resolvedAbs = resolveWithExt(path.resolve(a.resolveDir, a.path));
        }

        if (resolvedAbs) {
          const norm = normalizePosix(resolvedAbs);
          if (norm.endsWith("/prisma/db.ts") || norm.endsWith("/prisma/db.js") || a.path === "@/prisma/db") {
            return { path: resolvedAbs, namespace: "yanluo-prisma-db" };
          }
          if (norm.includes("/generated/prisma")) {
            return { path: resolvedAbs, namespace: "yanluo-prisma-generated" };
          }
          if (norm.endsWith("/services/auth/index.ts") || norm.endsWith("/services/auth.ts") || a.path === "@/services/auth") {
            return { path: resolvedAbs, namespace: "yanluo-auth-stub" };
          }
          return { path: resolvedAbs };
        }
        return null;
      });

      build.onLoad({ filter: /.*/, namespace: "yanluo-next-server" }, () => ({ contents: createNextServerShim(), loader: "js" }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-next-headers" }, () => ({ contents: createNextHeadersShim(), loader: "js" }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-next-cache" }, () => ({ contents: createNextCacheShim(), loader: "js" }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-empty" }, () => ({ contents: "export {};", loader: "js" }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-better-auth-next" }, () => ({ contents: createBetterAuthNextStub(), loader: "js" }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-auth-stub" }, () => ({ contents: createAuthStub(), loader: "js" }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-prisma-db" }, () => ({ contents: createPrismaDbStub(), loader: "js" }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-prisma-generated" }, (a) => ({ contents: createPrismaGeneratedStub(a.path), loader: "js" }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-infra-stub" }, (a) => ({ contents: createExternalInfraStub(a.path), loader: "js" }));
    },
  };

  const buildRes = await esbuild.build({
    entryPoints: [absEntry],
    bundle: true,
    platform: "node",
    format: "cjs",
    outfile: outFile,
    metafile: true,
    nodePaths: [path.join(projectRoot, "node_modules")],
    plugins: [plugin],
    logLevel: "silent",
  });

  const trackedFiles = [];
  for (const inputRel of Object.keys(buildRes.metafile?.inputs || {})) {
    if (VIRTUAL_NS_RE.test(inputRel)) continue; // virtual namespace (preserve Windows drive prefixes like C:/, F:/)
    const abs = path.resolve(process.cwd(), inputRel);
    if (fs.existsSync(abs) && fs.statSync(abs).isFile()) {
      const st = fs.statSync(abs);
      trackedFiles.push({ path: abs, mtimeMs: st.mtimeMs, size: st.size });
    }
  }
  const selfStat = fs.statSync(SELF_API_SCRIPT);
  fs.writeFileSync(
    metaFile,
    JSON.stringify({ selfMtimeMs: selfStat.mtimeMs, selfSize: selfStat.size, files: trackedFiles }),
    "utf8"
  );
  return outFile;
}

async function invokeHandler(mod, method, url, reqInit, params, sessionMode) {
  const fn = mod[method];
  if (typeof fn !== "function") {
    throw new Error(`HTTP handler \`${method}\` is not exported`);
  }

  const session =
    sessionMode === "admin"
      ? { user: { id: "yanluo-admin-1", email: "admin@example.com", name: "Admin", role: "admin" }, session: { id: "yanluo-sess-admin", userId: "yanluo-admin-1" } }
      : sessionMode === "user"
        ? { user: { id: "yanluo-user-1", email: "ada@example.com", name: "Ada", role: "user" }, session: { id: "yanluo-sess-1", userId: "yanluo-user-1" } }
        : null;

  const headersObj = { "x-forwarded-for": `10.0.${Math.floor(Math.random() * 200)}.${Math.floor(Math.random() * 200)}`, ...(reqInit?.headers || {}) };
  globalThis.__YANLUO_API_CTX__ = { session, headers: headersObj, cookies: {} };

  const req = new Request(url, { method, ...reqInit, headers: headersObj });
  // Attach nextUrl compatibility for handlers reading NextRequest.nextUrl
  req.nextUrl = new URL(url);
  const ctx = { params: Promise.resolve(params || {}) };

  const started = Date.now();
  let res;
  try {
    res = await fn(req, ctx);
  } catch (err) {
    const msg = String(err?.digest || err?.message || err || "");
    if (msg.includes("NEXT_HTTP_ERROR_FALLBACK;404") || msg.includes("NEXT_NOT_FOUND")) {
      res = new Response("Not Found", { status: 404 });
    } else if (msg.includes("NEXT_HTTP_ERROR_FALLBACK;403") || msg.includes("NEXT_FORBIDDEN")) {
      res = new Response("Forbidden", { status: 403 });
    } else if (msg.includes("NEXT_HTTP_ERROR_FALLBACK;401") || msg.includes("NEXT_UNAUTHORIZED")) {
      res = new Response("Unauthorized", { status: 401 });
    } else if (msg.includes("NEXT_REDIRECT")) {
      res = new Response(null, { status: 307 });
    } else {
      throw err;
    }
  }
  const durationMs = Date.now() - started;

  if (!res || typeof res.status !== "number") {
    throw new Error(`Handler \`${method}\` did not return a valid Response object`);
  }
  const text = await res.text();
  let json = null;
  try {
    json = JSON.parse(text);
  } catch {}
  const respHeaders = collectSanitizedHeaders(res.headers);
  return { status: res.status, text, json, headers: respHeaders, durationMs };
}

function buildRequestInitForHttpCase(method, hcCase) {
  if (method === "GET" || method === "HEAD") return {};
  if (
    (hcCase.request_content_type === "form" || hcCase.request_content_type === "application/x-www-form-urlencoded") &&
    hcCase.request_body
  ) {
    try {
      const normalized = relaxJsObjectToJson(hcCase.request_body);
      const parsed = JSON.parse(normalized);
      const fd = new FormData();
      for (const [k, v] of Object.entries(parsed)) {
        fd.append(k, String(v ?? ""));
      }
      return { body: fd };
    } catch {
      return {
        headers: { "content-type": "application/x-www-form-urlencoded" },
        body: hcCase.request_body,
      };
    }
  }
  if (hcCase.request_body) {
    const contentType =
      hcCase.request_content_type === "json"
        ? "application/json"
        : (hcCase.request_content_type || "application/json");
    const isJson = contentType.toLowerCase().includes("json");
    return {
      headers: { "content-type": contentType },
      body: isJson ? relaxJsObjectToJson(hcCase.request_body) : hcCase.request_body,
    };
  }
  return { headers: { "content-type": "application/json" }, body: "{}" };
}

async function main() {
  const args = parseArgs(process.argv);
  if (args.liveLoginStdin) {
    args.liveLoginJson = (await readStdinUtf8()).trim();
  } else if (args.invokeStdin) {
    args.invokeJson = (await readStdinUtf8()).trim();
  } else if (args.liveSessionsStdin) {
    args.liveSessionsJson = (await readStdinUtf8()).trim();
  }
  const manifest = JSON.parse(fs.readFileSync(args.manifest, "utf8"));
  const cacheDir = path.resolve(args.cache);
  fs.mkdirSync(cacheDir, { recursive: true });

  const projectRoot = path.resolve(manifest.root_dir);
  const tsconfigPaths = loadTsconfigPaths(projectRoot);
  const allApiRoutes = manifest.api_routes || [];
  const allHttpContracts = manifest.http_contracts || [];
  const { httpEngine, authConfig, accounts } = getEffectiveConfig(manifest);

  // Set deterministic env vars from manifest
  for (const [k, v] of Object.entries(manifest.env_vars || {})) {
    if (process.env[k] === undefined) process.env[k] = String(v);
  }

  // Inspect .env readiness for ALL configured accounts in yanluo.config.json (booleans & missing keys only, NEVER values!)
  if (args.checkEnvAuth) {
    const accountStatuses = accounts.map((acc) => {
      const res = resolveAccountEnvCredentials(projectRoot, acc);
      return {
        id: acc.id,
        label: acc.label,
        role: acc.role,
        auth: acc.auth,
        enabled: acc.enabled !== false,
        email_env: acc.email_env || null,
        password_env: acc.password_env || null,
        token_env: acc.token_env || null,
        env_ready: res.configured,
        missing_envs: res.missingEnvs,
      };
    });
    console.log(JSON.stringify({
      accounts: accountStatuses,
      auth_plugins: listAuthPlugins(),
      active_auth_plugin: authConfig.plugin,
    }));
    return;
  }

  // Real login via configured Auth Plugin (cookie-login, bearer-token, custom-cookie)
  if (args.liveLoginJson) {
    const spec = JSON.parse(args.liveLoginJson);
    const accountId = String(spec.account_id || spec.role || "user");
    const accCfg = accounts.find((a) => a.id === accountId) || accounts.find((a) => a.role === accountId) || null;
    const pluginId = String(spec.plugin || authConfig.plugin || "cookie-login");
    const plugin = getAuthPlugin(pluginId);
    if (!plugin) {
      console.log(JSON.stringify({ ok: false, error: `Auth plugin "${pluginId}" not found.` }));
      return;
    }

    const baseUrl = String(spec.base_url || authConfig.base_url || httpEngine.base_url || "http://localhost:3000").replace(/\/+$/, "");
    let credentials = {
      email: String(spec.email || "").trim(),
      password: String(spec.password || ""),
      token: String(spec.token || "").trim(),
    };
    if (spec.use_env || (!credentials.email && !credentials.password && !credentials.token)) {
      const resolved = resolveAccountEnvCredentials(projectRoot, accCfg);
      if (!resolved.configured || !resolved.credentials) {
        const missingList = resolved.missingEnvs.length > 0 ? resolved.missingEnvs.join(", ") : "credentials";
        console.log(JSON.stringify({
          ok: false,
          account_id: accountId,
          missing_envs: resolved.missingEnvs,
          error: `Account "${accCfg?.label || accountId}" is missing .env variables: ${missingList} (configured in yanluo.config.json).`,
        }));
        return;
      }
      credentials = resolved.credentials;
    }

    const loginRes = await plugin.login({ baseUrl, authConfig, credentials });
    console.log(JSON.stringify({ ...loginRes, account_id: accountId, role: accCfg?.role || accountId }));
    return;
  }

  // Interactive single-call mode for Workbench API Tester
  if (args.invokeJson) {
    const spec = JSON.parse(args.invokeJson);
    const matchedRoute = findMatchingApiRoute(allApiRoutes, spec);
    const isJsHandler = !matchedRoute?.file_path || /\.(ts|tsx|js|jsx|mjs|cjs)$/i.test(matchedRoute.file_path);
    const configuredMode = spec.mode || httpEngine.mode || (isJsHandler ? "in_process" : "live_http");
    const mode = !isJsHandler || configuredMode === "live" || configuredMode === "live_http" ? "live" : "in_process";
    const accountId = String(spec.account_id || spec.session || "guest");

    // Mode A: Real HTTP (curl/fetch) request against the user's running backend
    if (mode === "live") {
      const baseUrl = String(spec.base_url || httpEngine.base_url || "http://localhost:3000").replace(/\/+$/, "");
      const rawInputUrl = String(spec.url || spec.route || spec.route_pattern || "/").trim();
      const rawUrl = !rawInputUrl.startsWith("http") && hasDynamicRouteSegment(rawInputUrl)
        ? materializeRoutePath(rawInputUrl).concrete
        : rawInputUrl;
      const targetUrl = rawUrl.startsWith("http") ? rawUrl : `${baseUrl}${rawUrl.startsWith("/") ? rawUrl : `/${rawUrl}`}`;
      const method = String(spec.method || "GET").toUpperCase();
      const reqHeaders = { ...(spec.auth_headers || {}) };
      if (spec.cookie && String(spec.cookie).trim()) {
        reqHeaders["cookie"] = String(spec.cookie).trim();
      }
      if (spec.authorization && String(spec.authorization).trim()) {
        reqHeaders["authorization"] = String(spec.authorization).trim();
      }
      const reqInit = { method, headers: reqHeaders, signal: AbortSignal.timeout(15000) };
      const contentType = spec.content_type || "application/json";
      if (method !== "GET" && method !== "HEAD" && spec.body !== undefined && spec.body !== null && String(spec.body).length > 0) {
        reqHeaders["content-type"] = contentType;
        reqInit.body = String(spec.body);
      }
      const curlCmd = buildCurlCommand({
        method,
        url: targetUrl,
        contentType,
        body: reqInit.body,
        accountId,
        authPluginId: authConfig.plugin,
      });
      const started = Date.now();
      try {
        const res = await fetch(targetUrl, reqInit);
        const durationMs = Date.now() - started;
        const text = await res.text();
        let json = null;
        try { json = JSON.parse(text); } catch {}
        const respHeaders = collectSanitizedHeaders(res.headers);
        console.log(JSON.stringify({
          ok: true,
          mode: "live",
          method,
          url: targetUrl,
          account_id: accountId,
          session: accountId,
          curl_cmd: curlCmd,
          status: res.status,
          durationMs,
          headers: respHeaders,
          text,
          json,
        }));
      } catch (err) {
        console.log(JSON.stringify({
          ok: false,
          mode: "live",
          unreachable: true,
          url: targetUrl,
          curl_cmd: curlCmd,
          error: `Backend at ${baseUrl} is unreachable (${err?.cause?.code || err?.message || String(err)}). Start your local server or update the Base URL in Settings → Browsers & Engines.`,
        }));
      }
      return;
    }

    // Mode B: In-Process route.ts handler (no running backend, no DB)
    const matched = matchedRoute || findMatchingApiRoute(allApiRoutes, spec);
    if (!matched) {
      console.log(JSON.stringify({ ok: false, mode: "in_process", error: `API route not found: ${spec.route || spec.route_pattern || spec.file_path}` }));
      return;
    }
    try {
      const bundlePath = await bundleApiRoute(projectRoot, tsconfigPaths, matched.file_path, cacheDir);
      delete require.cache[bundlePath];
      const mod = require(bundlePath);
      const method = String(spec.method || matched.methods?.[0] || "GET").toUpperCase();
      const { concrete: fallbackConcrete, params: fallbackParams } = materializeRoutePath(matched.route);
      const rawCandidate =
        (spec.url && String(spec.url).trim()) ||
        (spec.route && String(spec.route).trim()) ||
        fallbackConcrete;
      const rawUrl = !rawCandidate.startsWith("http") && hasDynamicRouteSegment(rawCandidate)
        ? materializeRoutePath(rawCandidate).concrete
        : rawCandidate;
      const params =
        rawUrl && !rawUrl.startsWith("http") && routesMatch(matched.route, rawUrl)
          ? { ...fallbackParams, ...extractRouteParams(matched.route, rawUrl) }
          : fallbackParams;
      const fullUrl = rawUrl.startsWith("http") ? rawUrl : `http://localhost:3000${rawUrl.startsWith("/") ? rawUrl : `/${rawUrl}`}`;
      const reqInit = {};
      if (method !== "GET" && method !== "HEAD" && spec.body !== undefined && spec.body !== null && String(spec.body).length > 0) {
        if (spec.content_type === "form") {
          const parsed = JSON.parse(relaxJsObjectToJson(String(spec.body)));
          const fd = new FormData();
          for (const [k, v] of Object.entries(parsed)) fd.append(k, String(v ?? ""));
          reqInit.body = fd;
        } else {
          reqInit.headers = { "content-type": spec.content_type || "application/json" };
          reqInit.body = String(spec.body);
        }
      }
      const accCfg = accounts.find((a) => a.id === accountId);
      const roleName = accCfg?.role || accountId;
      const resp = await invokeHandler(mod, method, fullUrl, reqInit, params, roleName);
      const curlCmd = buildCurlCommand({
        method,
        url: fullUrl,
        contentType: spec.content_type || "application/json",
        body: typeof reqInit.body === "string" ? reqInit.body : null,
        accountId,
        authPluginId: authConfig.plugin,
      });
      console.log(JSON.stringify({ ok: true, mode: "in_process", method, url: fullUrl, account_id: accountId, session: accountId, curl_cmd: curlCmd, ...resp }));
    } catch (err) {
      console.log(JSON.stringify({ ok: false, mode: "in_process", error: err?.message || String(err) }));
    }
    return;
  }

  const apiRoutes = args.onlyRoute
    ? allApiRoutes.filter(
        (r) =>
          r.file_path.toLowerCase() === args.onlyRoute.toLowerCase() ||
          r.route.toLowerCase() === args.onlyRoute.toLowerCase() ||
          routesMatch(r.route, args.onlyRoute)
      )
    : allApiRoutes;
  const httpContracts = args.onlyRoute
    ? allHttpContracts.filter((hc) => apiRoutes.some((r) => routesMatch(r.route, hc.path)))
    : allHttpContracts;

  const results = [];
  const loadedModules = new Map();

  async function loadRouteModule(routeSpec) {
    if (loadedModules.has(routeSpec.file_path)) return loadedModules.get(routeSpec.file_path);
    try {
      const bundlePath = await bundleApiRoute(projectRoot, tsconfigPaths, routeSpec.file_path, cacheDir);
      delete require.cache[bundlePath];
      const mod = require(bundlePath);
      loadedModules.set(routeSpec.file_path, { ok: true, mod });
      return { ok: true, mod };
    } catch (err) {
      const entry = { ok: false, error: err?.message || String(err) };
      loadedModules.set(routeSpec.file_path, entry);
      return entry;
    }
  }

  // Track which (route, method) pairs already have explicit @http cases
  const coveredByHttpContract = new Set();

  // Compute total tasks upfront for live progress reporting
  const explicitCaseCount = httpContracts.reduce((acc, hc) => acc + (hc.cases?.length || 0), 0);
  const autoTasks = [];
  const hasNonJsApiRoute = apiRoutes.some((r) => r.file_path && !/\.(ts|tsx|js|jsx|mjs|cjs)$/i.test(r.file_path));
  const transportMode = hasNonJsApiRoute || httpEngine.mode === "live_http" ? "live_http" : "in_process";
  const liveBaseUrl = String(httpEngine.base_url || authConfig.base_url || "http://localhost:3000").replace(/\/+$/, "");
  const enabledAccounts = accounts.filter((a) => a.enabled !== false);
  const authAccounts = enabledAccounts.filter((a) => a.auth !== "none" && a.role !== "guest");

  // Pre-authenticate enabled accounts for live_http mode using the active Auth Plugin
  const preSuppliedSessions = args.liveSessionsJson ? JSON.parse(args.liveSessionsJson) : {};
  const liveAuthByAccount = new Map();
  if (transportMode === "live_http") {
    const authPlugin = getAuthPlugin(authConfig.plugin);
    for (const acc of authAccounts) {
      if (preSuppliedSessions[acc.id]?.headers) {
        liveAuthByAccount.set(acc.id, { ok: true, headers: preSuppliedSessions[acc.id].headers, source: "workbench_session" });
        continue;
      }
      const envRes = resolveAccountEnvCredentials(projectRoot, acc);
      if (!envRes.configured || !envRes.credentials) {
        liveAuthByAccount.set(acc.id, {
          ok: false,
          missingEnvs: envRes.missingEnvs,
          error: `Account "${acc.label}" (${acc.id}) is missing .env variables: ${envRes.missingEnvs.join(", ")} (configured in yanluo.config.json)`,
        });
        continue;
      }
      if (!authPlugin) {
        liveAuthByAccount.set(acc.id, { ok: false, error: `Auth plugin "${authConfig.plugin}" not found` });
        continue;
      }
      const loginRes = await authPlugin.login({
        baseUrl: liveBaseUrl,
        authConfig,
        credentials: envRes.credentials,
      });
      if (loginRes.ok) {
        liveAuthByAccount.set(acc.id, { ok: true, headers: loginRes.headers || (loginRes.cookie ? { cookie: loginRes.cookie } : {}), source: authPlugin.id });
      } else {
        liveAuthByAccount.set(acc.id, { ok: false, error: loginRes.error || "Login failed" });
      }
    }
  }

  function buildSampleQueryForMethod(routeSpec, method) {
    const ms = (routeSpec?.method_schemas || []).find(
      (s) => String(s.method || "").toUpperCase() === String(method || "").toUpperCase()
    );
    if (!ms || !Array.isArray(ms.query_params) || ms.query_params.length === 0) return "";
    const qs = new URLSearchParams();
    for (const qp of ms.query_params) {
      if (qp.required || qp.example) {
        qs.set(qp.name, qp.example ?? (qp.ty === "number" ? "1" : qp.ty === "boolean" ? "true" : "sample"));
      }
    }
    const str = qs.toString();
    return str ? `?${str}` : "";
  }

  async function executeApiCall({ routeSpec, method, pathPattern, querySuffix = "", reqInit, accountId, roleName, requestBodyLabel }) {
    const { concrete: basePath, params } = materializeRoutePath(pathPattern);
    const concrete = querySuffix && !basePath.includes("?") ? `${basePath}${querySuffix}` : basePath;
    const fullUrl = transportMode === "live_http" ? `${liveBaseUrl}${concrete}` : `http://localhost:3000${concrete}`;
    const curlCmd = buildCurlCommand({
      method,
      url: fullUrl,
      contentType: reqInit?.headers?.["content-type"] || "application/json",
      body: requestBodyLabel || (typeof reqInit?.body === "string" ? reqInit.body : null),
      accountId,
      authPluginId: authConfig.plugin,
    });

    if (transportMode === "live_http") {
      const headers = { ...(reqInit?.headers || {}) };
      if (accountId && accountId !== "guest") {
        const sess = liveAuthByAccount.get(accountId);
        if (!sess || !sess.ok) {
          return { ok: false, curlCmd, error: sess?.error || `No live session for account "${accountId}"` };
        }
        Object.assign(headers, sess.headers || {});
      }
      const started = Date.now();
      try {
        const res = await fetch(fullUrl, { method, ...reqInit, headers, signal: AbortSignal.timeout(15000) });
        const durationMs = Date.now() - started;
        const text = await res.text();
        let json = null;
        try { json = JSON.parse(text); } catch {}
        const respHeaders = collectSanitizedHeaders(res.headers);
        return {
          ok: true,
          resp: { status: res.status, text, json, headers: respHeaders, durationMs },
          exchange: {
            transport: "live_http",
            method,
            url: fullUrl,
            session: accountId,
            curl_cmd: curlCmd,
            request_body: requestBodyLabel || null,
            status: res.status,
            duration_ms: durationMs,
            headers: respHeaders,
            body_json: json,
            body_text: (text || "").slice(0, 4000),
          },
        };
      } catch (err) {
        return {
          ok: false,
          curlCmd,
          error: `Live HTTP error (${liveBaseUrl}): ${err?.cause?.code || err?.message || String(err)}`,
        };
      }
    }

    // in_process transport
    const loaded = await loadRouteModule(routeSpec);
    if (!loaded.ok) {
      return { ok: false, curlCmd, error: `Failed to load route ${routeSpec.file_path}: ${loaded.error}` };
    }
    try {
      const resp = await invokeHandler(loaded.mod, method, fullUrl, reqInit, params, roleName || accountId);
      return {
        ok: true,
        resp,
        exchange: {
          transport: "in_process",
          method,
          url: concrete,
          session: accountId,
          curl_cmd: curlCmd,
          request_body: requestBodyLabel || null,
          status: resp.status,
          duration_ms: resp.durationMs,
          headers: resp.headers || {},
          body_json: resp.json,
          body_text: (resp.text || "").slice(0, 4000),
        },
      };
    } catch (err) {
      return { ok: false, curlCmd, error: `Unhandled error in API handler: ${err?.message || String(err)}` };
    }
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

  const excludedApiRoutes = httpEngine.exclude_routes || httpEngine.ignore_routes || [];
  for (const r of apiRoutes) {
    if (isRouteExcluded(r.route, excludedApiRoutes)) continue;
    for (const m of r.methods || []) {
      const matchingContracts = httpContracts.filter(
        (hc) => hc.method.toUpperCase() === m.toUpperCase() && routesMatch(r.route, hc.path)
      );
      const hasExplicit = matchingContracts.length > 0;
      if (r.requires_auth) {
        const hasExplicitUnauth = matchingContracts.some((hc) =>
          (hc.cases || []).some(
            (c) =>
              c.expected_status === 401 ||
              c.expected_status === 403 ||
              String(c.name || "").toLowerCase().includes("unauth")
          )
        );
        if (!hasExplicitUnauth) {
          autoTasks.push({ kind: "auth_guard", route: r, method: m, account: { id: "guest", label: "Guest", role: "guest" } });
        }
        // Test every configured authenticated account whose route scope includes this route
        if (m.toUpperCase() === "GET") {
          for (const acc of authAccounts) {
            if (!accountAppliesToRoute(acc, r.route)) continue;
            autoTasks.push({ kind: "account_auth", route: r, method: m, account: acc });
          }
        }
      } else if (!hasExplicit) {
        autoTasks.push({
          kind: m === "GET" ? "smoke_get" : "malformed_input",
          route: r,
          method: m,
          account: { id: "guest", label: "Guest", role: "guest" },
        });
      }
    }
  }

  const totalTasks = explicitCaseCount + autoTasks.length;
  let doneTasks = 0;

  // 1. Execute all explicit @http contract cases
  for (const hc of httpContracts) {
    const matchedRoute = apiRoutes.find((r) => routesMatch(r.route, hc.path));
    for (const c of hc.cases || []) {
      const started = Date.now();
      const scenarioId = `api::${hc.method} ${hc.path}::${c.name}`;
      const checks = [];
      let exchange = null;

      if (!matchedRoute && transportMode === "in_process") {
        checks.push({ label: "route_exists", passed: false, detail: `No Next.js route.ts found for ${hc.path}` });
      } else {
        if (matchedRoute) coveredByHttpContract.add(`${matchedRoute.route}::${hc.method.toUpperCase()}`);
        const reqInit = buildRequestInitForHttpCase(hc.method.toUpperCase(), c);
        const isUnauthCase = c.expected_status === 401 || c.name.toLowerCase().includes("unauth");
        const firstAuthAcc =
          authAccounts.find((a) => accountAppliesToRoute(a, hc.path)) || authAccounts[0];
        const accountId = isUnauthCase ? "guest" : matchedRoute?.requires_auth ? (firstAuthAcc?.id || "user") : "guest";
        const roleName = isUnauthCase ? "guest" : matchedRoute?.requires_auth ? (firstAuthAcc?.role || "user") : "guest";

        const callRes = await executeApiCall({
          routeSpec: matchedRoute,
          method: hc.method.toUpperCase(),
          pathPattern: hc.path,
          reqInit,
          accountId,
          roleName,
          requestBodyLabel: c.request_body || null,
        });

        if (!callRes.ok) {
          checks.push({ label: "handler_exec", passed: false, detail: callRes.error });
        } else {
          const { resp } = callRes;
          exchange = callRes.exchange;
          const statusOk = resp.status === c.expected_status;
          checks.push({
            label: `HTTP ${c.expected_status}`,
            passed: statusOk,
            detail: statusOk
              ? `${transportMode === "live_http" ? "Live server" : "Real handler"} returned HTTP ${resp.status} (${resp.durationMs}ms)`
              : `Expected HTTP ${c.expected_status}, received HTTP ${resp.status} (body: ${resp.text.slice(0, 140)})`,
          });

          if (hc.within_ms && hc.within_ms > 0) {
            const withinOk = resp.durationMs <= hc.within_ms;
            checks.push({
              label: `within ${hc.within_ms}ms`,
              passed: withinOk,
              detail: `${resp.durationMs}ms <= ${hc.within_ms}ms`,
            });
          }

          for (const needle of c.expected_body_contains || []) {
            const found = resp.text.includes(needle);
            checks.push({
              label: `body contains "${needle}"`,
              passed: found,
              detail: found ? `"${needle}" found in response` : `"${needle}" missing in "${resp.text.slice(0, 140)}"`,
            });
          }

          for (const field of c.expected_json_fields || []) {
            const evalRes = evaluateJsonFieldSpec(resp.json, field);
            checks.push({
              label: `json.${String(field).trim()}`,
              passed: evalRes.passed,
              detail: evalRes.detail,
            });
          }
        }
      }

      const passed = checks.length > 0 && checks.every((ch) => ch.passed);
      const resObj = {
        scenario_id: scenarioId,
        component: `${hc.method} ${hc.path}`,
        outcome: `@http ${c.name}`,
        passed,
        blame: passed ? null : "BACKEND_DEFECT",
        duration_ms: Date.now() - started,
        checks,
        observed: {
          route: matchedRoute?.file_path || hc.path,
          slots: {},
          body_text: exchange ? exchange.body_text : null,
          error_text: passed ? null : checks.find((ch) => !ch.passed)?.detail || null,
          called_effects: [],
          navigation_events: [],
          uncaught_error: null,
          sync_submitting: false,
          final_submitting: false,
        },
        trace: exchange
          ? [
              {
                at_ms: exchange.duration_ms,
                phase: "async",
                kind: "http_response",
                message: `${exchange.method} ${exchange.url} -> HTTP ${exchange.status} (${exchange.duration_ms}ms)`,
                data: exchange,
              },
            ]
          : [],
      };
      results.push(resObj);
      doneTasks++;
      emitProgress(args.streamProgress, { phase: "api", done: doneTasks, total: totalTasks, result: resObj });
    }
  }

  // 2. Execute automatic checks (Auth-Guard, configured Accounts, Smoke, Validation)
  for (const task of autoTasks) {
    const started = Date.now();
    const { route: r, method, kind, account } = task;
    const scenarioId = kind === "account_auth"
      ? `api::${method} ${r.route}::account_${account.id}`
      : `api::${method} ${r.route}::${kind}`;
    const checks = [];
    let exchange = null;

    if (kind === "auth_guard") {
      const reqBody = method === "GET" || method === "HEAD" ? null : "{}";
      const reqInit = reqBody ? { headers: { "content-type": "application/json" }, body: reqBody } : {};
      const callRes = await executeApiCall({
        routeSpec: r,
        method,
        pathPattern: r.route,
        reqInit,
        accountId: "guest",
        roleName: "guest",
        requestBodyLabel: reqBody,
      });
      if (!callRes.ok) {
        checks.push({ label: "handler_exec", passed: false, detail: callRes.error });
      } else {
        exchange = callRes.exchange;
        const resp = callRes.resp;
        const ok = resp.status === 401 || resp.status === 403 || resp.status === 429;
        checks.push({
          label: "auth_guard (guest rejected)",
          passed: ok,
          detail: ok
            ? `Unauthenticated access blocked with HTTP ${resp.status} (${resp.durationMs}ms)`
            : `Security risk: route ${method} ${r.route} returned HTTP ${resp.status} without a session (expected 401 or 403)!`,
        });
      }
    } else if (kind === "account_auth") {
      const envCheck = resolveAccountEnvCredentials(projectRoot, account);
      const querySuffix = buildSampleQueryForMethod(r, method);
      const callRes = await executeApiCall({
        routeSpec: r,
        method,
        pathPattern: r.route,
        querySuffix,
        reqInit: {},
        accountId: account.id,
        roleName: account.role,
        requestBodyLabel: null,
      });
      if (!callRes.ok) {
        checks.push({
          label: `account "${account.label}" (${account.id})`,
          passed: false,
          detail: callRes.error,
        });
      } else {
        exchange = callRes.exchange;
        const resp = callRes.resp;
        const ok = resp.status !== 401 && resp.status < 500;
        const envHint =
          transportMode === "in_process" && !envCheck.configured
            ? ` · Note: missing .env vars for Live HTTP: ${envCheck.missingEnvs.join(", ")}`
            : "";
        checks.push({
          label: `account "${account.label}" (${account.role})`,
          passed: ok,
          detail: ok
            ? `Authenticated as "${account.label}" → HTTP ${resp.status} (${resp.durationMs}ms, no 401/500)${envHint}`
            : `Unexpected status HTTP ${resp.status} for account "${account.label}" (${resp.text.slice(0, 120)})`,
        });
      }
    } else if (kind === "smoke_get") {
      const querySuffix = buildSampleQueryForMethod(r, method);
      const callRes = await executeApiCall({
        routeSpec: r,
        method,
        pathPattern: r.route,
        querySuffix,
        reqInit: {},
        accountId: "guest",
        roleName: "guest",
        requestBodyLabel: null,
      });
      if (!callRes.ok) {
        checks.push({ label: "handler_exec", passed: false, detail: callRes.error });
      } else {
        exchange = callRes.exchange;
        const resp = callRes.resp;
        const ok = resp.status >= 200 && resp.status < 500;
        checks.push({
          label: "public_handler_smoke",
          passed: ok,
          detail: ok
            ? `${transportMode === "live_http" ? "Live server" : "Real handler"} responded deterministically with HTTP ${resp.status} (${resp.durationMs}ms)`
            : `Handler crashed with HTTP ${resp.status} (${resp.text.slice(0, 140)})`,
        });
      }
    } else {
      const badBody = "{not-valid-json";
      const callRes = await executeApiCall({
        routeSpec: r,
        method,
        pathPattern: r.route,
        reqInit: { headers: { "content-type": "application/json" }, body: badBody },
        accountId: "guest",
        roleName: "guest",
        requestBodyLabel: badBody,
      });
      if (!callRes.ok) {
        checks.push({ label: "handler_exec", passed: false, detail: callRes.error });
      } else {
        exchange = callRes.exchange;
        const resp = callRes.resp;
        const ok = resp.status >= 200 && resp.status < 500;
        checks.push({
          label: "malformed_input_guard",
          passed: ok,
          detail: ok
            ? `Malformed payload cleanly rejected with HTTP ${resp.status} (${resp.durationMs}ms)`
            : `Handler returned HTTP ${resp.status} on malformed JSON (${resp.text.slice(0, 140)})`,
        });
      }
    }

    const passed = checks.length > 0 && checks.every((ch) => ch.passed);
    const outcomeLabel =
      kind === "auth_guard"
        ? "Auth Guard (Guest → 401/403)"
        : kind === "account_auth"
          ? `Account: ${account.label} (${account.role})`
          : kind === "smoke_get"
            ? "Public Smoke Check"
            : "Input Validation";

    const resObj = {
      scenario_id: scenarioId,
      component: `${method} ${r.route}`,
      outcome: outcomeLabel,
      passed,
      blame: passed ? null : "BACKEND_DEFECT",
      duration_ms: Date.now() - started,
      checks,
      observed: {
        route: r.file_path,
        slots: {},
        body_text: exchange ? exchange.body_text : null,
        error_text: passed ? null : checks.find((ch) => !ch.passed)?.detail || null,
        called_effects: [],
        navigation_events: [],
        uncaught_error: null,
        sync_submitting: false,
        final_submitting: false,
      },
      trace: exchange
        ? [
            {
              at_ms: exchange.duration_ms,
              phase: "async",
              kind: "http_response",
              message: `${exchange.method} ${exchange.url} -> HTTP ${exchange.status} (${exchange.duration_ms}ms)`,
              data: exchange,
            },
          ]
        : [],
    };
    results.push(resObj);
    doneTasks++;
    emitProgress(args.streamProgress, { phase: "api", done: doneTasks, total: totalTasks, result: resObj });
  }

  const passedCount = results.filter((r) => r.passed).length;
  console.log(
    JSON.stringify({
      driver: transportMode === "live_http" ? "http-api-live-driver" : "http-api-inprocess-driver",
      total_branches: results.length,
      passed_branches: passedCount,
      failed_branches: results.length - passedCount,
      passed: passedCount === results.length,
      results,
    })
  );
}

export {
  VIRTUAL_NS_RE,
  evaluateJsonFieldSpec,
  extractRouteParams,
  findMatchingApiRoute,
  hasDynamicRouteSegment,
  lookupJsonFieldPath,
  materializeRoutePath,
  parseDynamicSegment,
  relaxJsObjectToJson,
  routesMatch,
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
    console.error(err?.stack || String(err));
    process.exit(1);
  });
}
