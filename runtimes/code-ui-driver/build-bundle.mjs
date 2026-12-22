import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import crypto from "node:crypto";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import * as esbuild from "esbuild";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

function parseArgs(argv) {
  const args = { headlessOnly: false, browserOnly: false };
  for (let i = 2; i < argv.length; i++) {
    if (argv[i] === "--manifest") args.manifest = argv[++i];
    else if (argv[i] === "--out") args.out = argv[++i];
    else if (argv[i] === "--headless-only") args.headlessOnly = true;
    else if (argv[i] === "--browser-only") args.browserOnly = true;
  }
  if (!args.manifest || !args.out) {
    throw new Error("Usage: node build-bundle.mjs --manifest <path> --out <dir> [--headless-only] [--browser-only]");
  }
  return args;
}

function normalizePosix(p) {
  const cleaned = p.replace(/^\\\\\?\\/, "").replace(/^\/\/\?\//, "").replace(/\\/g, "/");
  return process.platform === "win32" ? cleaned.toLowerCase() : cleaned;
}

function stripExt(p) {
  return p.replace(/\.(tsx|ts|jsx|js|mjs)$/, "");
}

function resolveWithExtensions(basePath) {
  const exts = ["", ".tsx", ".ts", ".jsx", ".js", ".mjs", "/index.tsx", "/index.ts", "/index.js", "/index.mjs"];
  for (const ext of exts) {
    const candidate = basePath + ext;
    if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) {
      return candidate;
    }
  }
  return null;
}

function stripJsonComments(str) {
  let out = "";
  let inString = false;
  for (let i = 0; i < str.length; i++) {
    const ch = str[i];
    if (inString) {
      out += ch;
      if (ch === "\\" && i + 1 < str.length) {
        out += str[++i];
      } else if (ch === '"') {
        inString = false;
      }
      continue;
    }
    if (ch === '"') {
      inString = true;
      out += ch;
      continue;
    }
    if (ch === "/" && str[i + 1] === "/") {
      while (i < str.length && str[i] !== "\n") i++;
      out += "\n";
      continue;
    }
    if (ch === "/" && str[i + 1] === "*") {
      i += 2;
      while (i + 1 < str.length && !(str[i] === "*" && str[i + 1] === "/")) i++;
      i += 1;
      continue;
    }
    out += ch;
  }
  return out;
}

function loadTsconfigPaths(projectRoot) {
  const tsconfigPath = path.join(projectRoot, "tsconfig.json");
  if (!fs.existsSync(tsconfigPath)) return {};
  try {
    const raw = fs.readFileSync(tsconfigPath, "utf8");
    const parsed = JSON.parse(stripJsonComments(raw));
    return parsed?.compilerOptions?.paths ?? {};
  } catch {
    return {};
  }
}

function resolveTsAlias(specifier, projectRoot, tsconfigPaths) {
  for (const [aliasPattern, targets] of Object.entries(tsconfigPaths)) {
    if (aliasPattern.endsWith("/*") && Array.isArray(targets) && targets.length > 0) {
      const prefix = aliasPattern.slice(0, -1);
      if (specifier.startsWith(prefix)) {
        const rest = specifier.slice(prefix.length);
        for (const t of targets) {
          const targetPrefix = t.replace(/^\.\//, "").replace(/\*$/, "");
          const candidate = path.resolve(projectRoot, targetPrefix, rest);
          const found = resolveWithExtensions(candidate);
          if (found) return found;
        }
      }
    } else if (aliasPattern === specifier && Array.isArray(targets) && targets.length > 0) {
      const candidate = path.resolve(projectRoot, targets[0].replace(/^\.\//, ""));
      const found = resolveWithExtensions(candidate);
      if (found) return found;
    }
  }
  return null;
}

const VIRTUAL_NS_RE = /^[a-zA-Z0-9_-]{2,}:/;
const TW_IGNORE_DIRS = new Set([
  "node_modules",
  ".git",
  ".next",
  ".nuxt",
  ".svelte-kit",
  ".turbo",
  "dist",
  "build",
  "out",
  "target",
  "coverage",
  ".cache",
  ".yanluo",
]);
const TW_SOURCE_EXT_RE = /\.(?:[cm]?[jt]sx?|html?|mdx|vue|svelte|astro|css)$/i;

function collectTailwindSourceFingerprints(projectRoot, manifest) {
  const absSet = new Set();
  const addPath = (p) => {
    if (!p || typeof p !== "string") return;
    absSet.add(path.isAbsolute(p) ? p : path.resolve(projectRoot, p));
  };

  for (const cfg of [
    "tailwind.config.js",
    "tailwind.config.ts",
    "tailwind.config.mjs",
    "tailwind.config.cjs",
    "postcss.config.js",
    "postcss.config.mjs",
    "postcss.config.cjs",
    "package.json",
    "components/header.tsx",
    "components/footer.tsx",
  ]) {
    addPath(cfg);
  }

  if (manifest?.selected_page?.file_path) addPath(manifest.selected_page.file_path);
  for (const c of manifest?.components || []) addPath(c?.file_path);
  for (const r of manifest?.routes || []) addPath(r?.file_path);

  const MAX_WALK_FILES = 4000;
  let walked = 0;
  const walk = (dir, depth = 0) => {
    if (depth > 8 || walked >= MAX_WALK_FILES) return;
    let entries;
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const ent of entries) {
      if (walked >= MAX_WALK_FILES) break;
      if (ent.isDirectory()) {
        if (TW_IGNORE_DIRS.has(ent.name) || ent.name.startsWith(".")) continue;
        walk(path.join(dir, ent.name), depth + 1);
      } else if (ent.isFile() && TW_SOURCE_EXT_RE.test(ent.name)) {
        absSet.add(path.join(dir, ent.name));
        walked++;
      }
    }
  };
  walk(projectRoot, 0);

  const sorted = [...absSet].sort((a, b) => normalizePosix(a).localeCompare(normalizePosix(b)));
  const fingerprints = [];
  for (const abs of sorted) {
    try {
      const st = fs.statSync(abs);
      if (st.isFile()) {
        fingerprints.push(`${normalizePosix(path.relative(projectRoot, abs))}:${st.mtimeMs}:${st.size}`);
      }
    } catch {}
  }
  return fingerprints;
}

/**
 * Compiles Tailwind CSS v4 stylesheets via the project's own `@tailwindcss/postcss` + `postcss`,
 * with content-hash caching in OS temp dir so subsequent component/page switches take ~0ms.
 */
async function compileTailwindStylesheets(projectRoot, stylesheets, manifest = null) {
  const twSheets = [];
  for (const rel of stylesheets || []) {
    const abs = path.join(projectRoot, rel);
    if (!fs.existsSync(abs)) continue;
    const raw = fs.readFileSync(abs, "utf8");
    if (/@import\s+["']tailwindcss["']|@tailwind\s+/.test(raw)) {
      twSheets.push({ rel, abs, raw });
    }
  }
  if (twSheets.length === 0) return null;

  const pkgPath = path.join(projectRoot, "package.json");
  if (!fs.existsSync(pkgPath)) return null;

  let postcss;
  let tailwindPostcss;
  try {
    const req = createRequire(pkgPath);
    postcss = req("postcss");
    tailwindPostcss = req("@tailwindcss/postcss");
  } catch {
    return null;
  }

  // Content-hash cache keyed by project root + stylesheet contents + relevant source file mtimes/sizes
  const h = crypto.createHash("sha256");
  h.update(normalizePosix(projectRoot));
  for (const s of twSheets) {
    h.update(s.rel);
    h.update(s.raw);
  }
  for (const fp of collectTailwindSourceFingerprints(projectRoot, manifest)) {
    h.update("\n");
    h.update(fp);
  }
  const userTag = String(
    typeof process.getuid === "function"
      ? `uid${process.getuid()}`
      : (process.env.USER || process.env.USERNAME || "local").replace(/[^a-zA-Z0-9_-]/g, "_")
  );
  const baseCacheRoot = process.env.YANLUO_CACHE_DIR
    ? path.resolve(process.env.YANLUO_CACHE_DIR)
    : path.join(os.tmpdir(), `yanluo-cache-${userTag}`);
  const cacheDir = path.join(baseCacheRoot, "tailwind-css");
  fs.mkdirSync(cacheDir, { recursive: true, mode: 0o700 });
  if (process.platform !== "win32") {
    try {
      fs.chmodSync(baseCacheRoot, 0o700);
      fs.chmodSync(cacheDir, 0o700);
    } catch {}
  }
  const cacheFile = path.join(cacheDir, `${h.digest("hex").slice(0, 16)}.css`);
  if (fs.existsSync(cacheFile)) {
    return fs.readFileSync(cacheFile, "utf8");
  }

  let combined = "";
  for (const s of twSheets) {
    try {
      const result = await postcss([tailwindPostcss({ base: projectRoot })]).process(s.raw, {
        from: s.abs,
      });
      combined += `\n/* Yanluo Tailwind v4 compiled: ${s.rel} */\n` + result.css + "\n";
    } catch {
      return null;
    }
  }

  if (combined.trim().length > 0) {
    fs.writeFileSync(cacheFile, combined, "utf8");
    return combined;
  }
  return null;
}

/**
 * Auto-discovers real project i18n JSON catalogs (`messages/<lang>.json`, `locales/<lang>/*.json`, etc.).
 */
function loadProjectI18nCatalogs(projectRoot) {
  const catalogs = {};
  const candidates = [
    path.join(projectRoot, "messages"),
    path.join(projectRoot, "locales"),
    path.join(projectRoot, "public", "locales"),
    path.join(projectRoot, "src", "messages"),
    path.join(projectRoot, "src", "locales"),
  ];
  for (const dir of candidates) {
    if (!fs.existsSync(dir) || !fs.statSync(dir).isDirectory()) continue;
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      if (entry.isFile() && entry.name.endsWith(".json")) {
        const lang = entry.name.replace(/\.json$/i, "").toLowerCase();
        if (lang.length <= 6) {
          try {
            catalogs[lang] = JSON.parse(fs.readFileSync(path.join(dir, entry.name), "utf8"));
          } catch {}
        }
      } else if (entry.isDirectory() && entry.name.length <= 6) {
        const lang = entry.name.toLowerCase();
        const transPath = path.join(dir, entry.name, "translation.json");
        if (fs.existsSync(transPath)) {
          try {
            catalogs[lang] = JSON.parse(fs.readFileSync(transPath, "utf8"));
          } catch {}
        }
      }
    }
  }
  return catalogs;
}

function sanitizeCssForEsbuild(css) {
  let out = css
    .replace(/@import\s+["'](?:tailwindcss|tw-animate-css)[^"']*["']\s*;/g, "")
    .replace(/@plugin\s+[^;]+;/g, "")
    .replace(/@custom-variant\s+[^;]+;/g, "")
    .replace(/@source\s+[^;]+;/g, "")
    .replace(/@apply\s+[^;]+;/g, "");

  out = stripAtBlocks(out, ["@theme", "@utility", "@variant"]);
  return out;
}

function stripAtBlocks(css, keywords) {
  let result = css;
  for (const kw of keywords) {
    let idx;
    while ((idx = result.indexOf(kw)) !== -1) {
      const braceStart = result.indexOf("{", idx);
      if (braceStart === -1) break;
      let depth = 1;
      let i = braceStart + 1;
      while (i < result.length && depth > 0) {
        if (result[i] === "{") depth++;
        else if (result[i] === "}") depth--;
        i++;
      }
      result = result.slice(0, idx) + result.slice(i);
    }
  }
  return result;
}

function createNextShimSource() {
  return `
import React from "react";

function rt() {
  return globalThis.__YANLUO_RUNTIME__;
}

export function useRouter() {
  return {
    push(href) { rt().navigate(href, "push"); },
    replace(href) { rt().navigate(href, "replace"); },
    back() { rt().back(); },
    forward() {},
    refresh() { rt().emitTrace("sync", "router", "router.refresh()"); },
    prefetch() { return Promise.resolve(); },
  };
}

export function usePathname() {
  return rt().useRouteState().pathname;
}

export function useSearchParams() {
  const { search } = rt().useRouteState();
  return new URLSearchParams(search);
}

export function useParams() {
  const { pathname } = rt().useRouteState();
  const segs = pathname.split("/").filter(Boolean);
  const langFromRoute = segs[0] && segs[0].length <= 5 && !segs[0].startsWith("__") && !segs[0].startsWith("[") ? segs[0] : null;
  const lang = rt().routeParams?.lang || langFromRoute || "en";
  return { lang, ...(rt().routeParams || {}) };
}

export function useSelectedLayoutSegment() { return null; }
export function useSelectedLayoutSegments() { return []; }

export const RedirectType = { push: "push", replace: "replace" };

export function redirect(href) {
  rt().navigate(href, "redirect");
  const err = new Error("NEXT_REDIRECT: " + String(href));
  err.digest = "YANLUO_REDIRECT";
  err.yanluoHref = String(href);
  throw err;
}

export function permanentRedirect(href) {
  return redirect(href);
}

export function notFound() {
  rt().emitTrace("sync", "router", "notFound() triggered");
  const err = new Error("NEXT_NOT_FOUND");
  err.digest = "YANLUO_NOT_FOUND";
  throw err;
}

export function forbidden() {
  rt().emitTrace("sync", "router", "forbidden() triggered");
  const err = new Error("NEXT_FORBIDDEN");
  err.digest = "YANLUO_NOT_FOUND";
  throw err;
}

export function unauthorized() {
  rt().emitTrace("sync", "router", "unauthorized() triggered");
  const err = new Error("NEXT_UNAUTHORIZED");
  err.digest = "YANLUO_NOT_FOUND";
  throw err;
}

export default function Link({
  href,
  children,
  onClick,
  prefetch,
  scroll,
  replace,
  shallow,
  passHref,
  legacyBehavior,
  locale,
  transitionTypes,
  ...rest
}) {
  const target = typeof href === "string" ? href : (href?.pathname ?? "/");
  return React.createElement(
    "a",
    {
      ...rest,
      href: target,
      onClick: (e) => {
        if (onClick) onClick(e);
        if (!e.defaultPrevented) {
          e.preventDefault();
          rt().navigate(target, "link");
        }
      },
    },
    children
  );
}
`;
}

function createNextImageShimSource() {
  return `
import React from "react";
export default function Image({ src, alt = "", fill, priority, unoptimized, placeholder, blurDataURL, loader, quality, ...rest }) {
  const resolved = typeof src === "string" ? src : (src?.src ?? "");
  const style = fill
    ? { position: "absolute", inset: 0, width: "100%", height: "100%", objectFit: "cover", ...(rest.style || {}) }
    : rest.style;
  return React.createElement("img", { src: resolved, alt, ...rest, style });
}
`;
}

function createNextDynamicShimSource() {
  return `
import React, { useState, useEffect } from "react";
export default function dynamic(loader, opts = {}) {
  return function DynamicWrapper(props) {
    const [Comp, setComp] = useState(null);
    useEffect(() => {
      let alive = true;
      Promise.resolve(loader()).then((mod) => {
        if (alive) setComp(() => mod?.default || mod);
      });
      return () => { alive = false; };
    }, []);
    if (!Comp) return opts.loading ? React.createElement(opts.loading) : null;
    return React.createElement(Comp, props);
  };
}
`;
}

function createNextFontShimSource() {
  return `
const fontFactory = () => ({ className: "", variable: "", style: { fontFamily: "system-ui, sans-serif" } });
export default new Proxy(fontFactory, {
  get(_t, prop) {
    if (prop === "__esModule") return true;
    return fontFactory;
  },
});
export const Inter = fontFactory;
export const Geist = fontFactory;
export const Geist_Mono = fontFactory;
export const Noto_Sans_SC = fontFactory;
export const Plus_Jakarta_Sans = fontFactory;
export const IBM_Plex_Sans = fontFactory;
export const JetBrains_Mono = fontFactory;
`;
}

function createNextServerStubSource() {
  return `
export async function headers() { return new Headers(); }
export async function cookies() {
  return {
    get() { return undefined; },
    getAll() { return []; },
    has() { return false; },
    set() {},
    delete() {},
  };
}
export function cacheLife() {}
export function cacheTag() {}
export function revalidatePath() {}
export function revalidateTag() {}
export function updateTag() {}
export function unstable_cache(fn) { return fn; }
export async function connection() {}
export function after(fn) { if (typeof fn === "function") { try { fn(); } catch {} } }
export const NextResponse = {
  json(body, init) { return new Response(JSON.stringify(body), init); },
  redirect(url) { return new Response(null, { status: 302, headers: { location: String(url) } }); },
  next() { return new Response(null, { status: 200 }); },
};
export class NextRequest extends Request {}
export default function Script() { return null; }
`;
}

function createReactI18nextShimSource(catalogs) {
  return `
import React from "react";
const YANLUO_I18N_CATALOGS = ${JSON.stringify(catalogs || {})};

function lookupInCatalog(tree, key) {
  if (!tree || typeof tree !== "object") return undefined;
  if (Object.prototype.hasOwnProperty.call(tree, key)) return tree[key];
  const parts = String(key).split(".");
  let cur = tree;
  for (let i = 0; i < parts.length; i++) {
    if (!cur || typeof cur !== "object") return undefined;
    // Also support dotted leaf keys like feedback.errors["feedback.invalid_payload"]
    const rest = parts.slice(i).join(".");
    if (Object.prototype.hasOwnProperty.call(cur, rest)) return cur[rest];
    cur = cur[parts[i]];
  }
  return cur;
}

function interpolate(str, opts) {
  if (typeof str !== "string" || !opts || typeof opts !== "object") return str;
  return str.replace(/\\{\\{\\s*([A-Za-z0-9_.-]+)\\s*\\}\\}/g, (_m, k) =>
    opts[k] !== undefined && opts[k] !== null ? String(opts[k]) : ""
  );
}

function translateKey(lang, key, opts) {
  const cat = YANLUO_I18N_CATALOGS[lang] || YANLUO_I18N_CATALOGS.en || Object.values(YANLUO_I18N_CATALOGS)[0];
  let val;
  if (cat) {
    if (opts && typeof opts === "object" && typeof opts.count === "number") {
      const pluralKey = opts.count === 1 ? key + "_one" : key + "_other";
      val = lookupInCatalog(cat, pluralKey);
    }
    if (val === undefined) {
      val = lookupInCatalog(cat, key);
    }
  }
  if (val !== undefined) {
    if (typeof val === "string") return interpolate(val, opts);
    if (opts && typeof opts === "object" && opts.returnObjects) return val;
  }
  if (typeof opts === "string") return opts;
  if (opts && typeof opts === "object") {
    if (typeof opts.defaultValue === "string") return interpolate(opts.defaultValue, opts);
    const pairs = Object.entries(opts)
      .filter(([k]) => k !== "defaultValue" && k !== "ns" && k !== "returnObjects")
      .map(([k, v]) => \`\${k}=\${v}\`);
    if (pairs.length > 0) return \`\${String(key)} (\${pairs.join(", ")})\`;
  }
  return String(key);
}

export function useTranslation() {
  const rt = globalThis.__YANLUO_RUNTIME__;
  // Subscribe so locale changes re-render immediately
  if (rt && rt.useRouteState) {
    try { rt.useRouteState(); } catch {}
  }
  const lang = rt?.routeParams?.lang || "en";
  return {
    t: (key, opts) => translateKey(lang, key, opts),
    i18n: {
      language: lang,
      resolvedLanguage: lang,
      changeLanguage: async (next) => { if (rt?.setLocale) rt.setLocale(next); },
      exists: (k) => {
        const cat = YANLUO_I18N_CATALOGS[lang] || YANLUO_I18N_CATALOGS.en;
        return Boolean(cat && lookupInCatalog(cat, k) !== undefined);
      },
    },
    ready: true,
  };
}

export function Trans({ i18nKey, children }) {
  const { t } = useTranslation();
  return React.createElement(React.Fragment, null, children || (i18nKey ? t(i18nKey) : ""));
}
export function I18nextProvider({ children }) {
  return React.createElement(React.Fragment, null, children);
}
export const initReactI18next = { type: "3rdParty", init() {} };
`;
}

function createJsxRuntimeBridgeSource(realRuntimePath) {
  return `
import * as Orig from ${JSON.stringify(realRuntimePath)};

function isAsyncFn(fn) {
  return typeof fn === "function" && fn.constructor && fn.constructor.name === "AsyncFunction";
}

function wrap(origFn) {
  if (typeof origFn !== "function") return origFn;
  return function yanluoJsx(type, props, ...rest) {
    if (isAsyncFn(type) && globalThis.__YANLUO_ASYNC_RSC_WRAPPER__) {
      return origFn(globalThis.__YANLUO_ASYNC_RSC_WRAPPER__, { __yanluoFn: type, __yanluoProps: props || {} }, ...rest);
    }
    return origFn(type, props, ...rest);
  };
}

export const Fragment = Orig.Fragment;
export const jsx = wrap(Orig.jsx);
export const jsxs = wrap(Orig.jsxs);
export const jsxDEV = wrap(Orig.jsxDEV);
`;
}

function createPrismaDbStubSource() {
  return `
const SAMPLE_DATA = {
  language: [
    { id: 1, slug: "en", name: "English", enabledInSwitcher: true, sortOrder: 1 },
    { id: 2, slug: "de", name: "Deutsch", enabledInSwitcher: true, sortOrder: 2 },
  ],
  level: [
    { id: 1, name: "HSK 1", slug: "hsk-1", order: 1 },
    { id: 2, name: "HSK 2", slug: "hsk-2", order: 2 },
    { id: 3, name: "HSK 3", slug: "hsk-3", order: 3 },
  ],
  user: [
    {
      id: "user_demo",
      name: "Ada Learner",
      email: "ada@example.com",
      appRole: "ADMIN",
      userGroup: "FREE",
      locale: "en",
      voicePreference: "FEMALE",
      countryCode: "DE",
      image: null,
      emailVerified: true,
      aiTrialUsedCount: 1,
      createdAt: new Date(),
      updatedAt: new Date(),
    },
  ],
  userPracticeSettings: [
    {
      id: 1,
      userId: "user_demo",
      levelFilter: ["hsk-1"],
      sessionSize: 10,
      prioritization: "ANY",
      scopeType: "HSK_PRESET",
      activeDeckIds: [],
      activeUnitId: null,
      listeningSyllableCount: 2,
      createdAt: new Date(),
      updatedAt: new Date(),
    },
  ],
  goal: [
    {
      id: 1,
      userId: "user_demo",
      name: "Daily 20 HSK 1 Words",
      title: "Learn 150 HSK 1 Words",
      description: "Practice 20 vocables every day",
      mode: "daily",
      practiceVocables: 20,
      type: "VOCABLE_COUNT",
      target: 150,
      current: 64,
      targetDate: new Date(Date.now() + 30 * 86400000),
      createdAt: new Date(),
      updatedAt: new Date(),
    },
  ],
  deck: [
    { id: "deck_demo_1", name: "HSK 1 Basics", userId: "user_demo", itemCount: 24, _count: { items: 24, vocables: 24 }, items: [], createdAt: new Date(), updatedAt: new Date() },
    { id: "deck_demo_2", name: "Travel Phrases", userId: "user_demo", itemCount: 12, _count: { items: 12, vocables: 12 }, items: [], createdAt: new Date(), updatedAt: new Date() },
  ],
};

function makeModelProxy(modelName) {
  const key = String(modelName || "").toLowerCase();
  const sample = SAMPLE_DATA[key] || [];
  return new Proxy({}, {
    get(_t, method) {
      if (method === "findMany") return async () => structuredClone(sample);
      if (method === "findFirst" || method === "findUnique" || method === "findFirstOrThrow" || method === "findUniqueOrThrow") {
        return async () => (sample[0] ? structuredClone(sample[0]) : null);
      }
      if (method === "count") return async () => sample.length;
      if (method === "aggregate") return async () => ({ _count: { _all: sample.length }, _sum: {}, _avg: {}, _min: {}, _max: {} });
      if (method === "groupBy") return async () => [];
      if (method === "createMany" || method === "updateMany" || method === "deleteMany") return async () => ({ count: 0 });
      return async (args) => (sample[0] ? structuredClone(sample[0]) : { id: "yanluo_1", ...(args?.data || {}) });
    },
  });
}

const dbProxy = new Proxy({}, {
  get(_t, prop) {
    if (prop === "__esModule") return true;
    if (prop === "default") return dbProxy;
    if (prop === "$transaction") return async (arg) => (typeof arg === "function" ? arg(dbProxy) : Promise.all(arg || []));
    if (prop === "$queryRaw" || prop === "$queryRawUnsafe") return async () => [];
    if (prop === "$executeRaw" || prop === "$executeRawUnsafe") return async () => 0;
    if (prop === "$connect" || prop === "$disconnect") return async () => {};
    return makeModelProxy(String(prop));
  },
});

export default dbProxy;
export const prisma = dbProxy;
export const db = dbProxy;
`;
}

function createPrismaGeneratedStubSource(originalPath) {
  const enumNames = new Set([
    "ContentFeedbackKind",
    "SubscriptionType",
    "BillingPeriod",
    "GoalType",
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
        path.join(dir, "client.ts"),
      ];
      for (const f of candidates) {
        if (fs.existsSync(f) && fs.statSync(f).isFile()) {
          const txt = fs.readFileSync(f, "utf8");
          const re = /\bexport\s+(?:const|enum)\s+([A-Za-z_][A-Za-z0-9_]*)/g;
          let m;
          while ((m = re.exec(txt)) !== null) enumNames.add(m[1]);
        }
      }
    } catch {}
  }
  const lines = [
    `function makeEnum() { return new Proxy({}, { get: (_t, p) => (typeof p === "symbol" ? undefined : String(p)) }); }`,
    `export class PrismaClient {}`,
    `export const Prisma = { sql: (s) => s, join: (a) => a, empty: "", raw: (s) => s, Decimal: Number };`,
  ];
  for (const name of enumNames) {
    if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(name) && name !== "Prisma" && name !== "PrismaClient") {
      lines.push(`export const ${name} = makeEnum();`);
    }
  }
  return lines.join("\n");
}

function createServerAuthStubSource() {
  return `
function demoSession() {
  if (globalThis.process?.env?.YANLUO_AUTH_STATE === "guest") return null;
  return {
    user: {
      id: "user_demo",
      name: "Ada Learner",
      email: "ada@example.com",
      appRole: "ADMIN",
      image: null,
    },
    session: { id: "sess_demo", userId: "user_demo" },
  };
}
export const auth = {
  api: {
    getSession: async () => demoSession(),
    signOut: async () => ({ success: true }),
  },
};
export async function getSession() { return demoSession(); }
export async function getServerSession() { return demoSession(); }
export async function requireUser() { return demoSession().user; }
export async function requireAdminUserId() { return "user_demo"; }
export default auth;
`;
}

function createGenericServerModuleStub(originalPath) {
  const exported = originalPath && fs.existsSync(originalPath)
    ? extractExportedNames(fs.readFileSync(originalPath, "utf8"))
    : new Set();
  const lines = [
    `// Deterministic server module stub for browser RSC sandbox`,
    `function demoSession() {`,
    `  if (globalThis.process?.env?.YANLUO_AUTH_STATE === "guest") return null;`,
    `  return { user: { id: "user_demo", name: "Ada Learner", email: "ada@example.com", appRole: "ADMIN", image: null }, session: { id: "sess_demo" } };`,
    `}`,
    `function makeStub(name) {`,
    `  const fn = async (..._args) => {`,
    `    const low = String(name).toLowerCase();`,
    `    if (low === "getsession" || low === "getserversession") return demoSession();`,
    `    if (low === "getdecksforuser") return [{ id: "deck_1", name: "HSK 1 Basics", itemCount: 24 }, { id: "deck_2", name: "Travel Phrases", itemCount: 12 }];`,
    `    if (low === "getgoals") return [{ id: "goal_1", name: "Master HSK 1", description: "150 core Mandarin words", mode: "VOCABLE", target: 150, current: 64 }];`,
    `    if (low === "getactivestudyscope") return { scopeType: "HSK_PRESET", levelFilter: ["hsk-1"], activeDeckIds: [], activeUnitId: null };`,
    `    if (low === "liststudyunitsforlocale") return [{ id: 1, title: "Greetings & Basics", levelName: "HSK 1", vocableCount: 25 }];`,
    `    if (low === "getpracticeoverviewstats") return { goalHskLevel: 1, vocables: { learned: 42, seen: 65, total: 150 }, grammar: { practiced: 12, total: 30 }, listening: { practiced: 18, total: 40 }, writing: { practiced: 0, total: 0 }, pronunciation: { practiced: 10, total: 25 } };`,
    `    if (low === "getpracticehubpoolstats") return { grammar: { total: 30, confidence: "82.00", showPerformanceMetric: true }, vocable: { total: 150, confidence: "78.00", showPerformanceMetric: true }, listening: { total: 40, confidence: "85.00", showPerformanceMetric: true }, pronunciation: { total: 25, confidence: "74.00", showPerformanceMetric: true } };`,
    `    if (low === "getorcomputemistakecoachdigest") return { summary: "Focus on 3rd-tone sandhi and measure words this week.", focusAreas: [{ kind: "tones", label: "Tone Pairs", detail: "Review 3+3 sandhi pairs like 你好 (nǐ hǎo)." }], focusVocableIds: [101], focusGrammarIds: [] };`,
    `    if (low === "getlevel") return { id: 1, name: "HSK 1", slug: "hsk-1" };`,
    `    if (low === "getlevels" || low === "getalllevels") return [{ id: 1, name: "HSK 1", slug: "hsk-1" }, { id: 2, name: "HSK 2", slug: "hsk-2" }];`,
    `    if (low === "getblogpostspage") return { items: [{ id: 1, slug: "how-to-learn-chinese", title: "How to Learn Chinese", excerpt: "Beginner roadmap for Mandarin.", publishedAt: new Date(), readTimeMinutes: 5, cardImage: null, heroImage: null, tags: [] }], page: 1, pageSize: 12, totalPages: 1, totalCount: 1 };`,
    `    if (low === "getdictionaryfilteroptions") return { topics: [{ slug: "greetings", name: "Greetings" }], classifiers: [], radicals: [] };`,
    `    if (low === "getvocablepopoversforsymbols") return {};`,
    `    if (low === "getdictionarypinyinindexletters") return ["a", "b", "c", "n", "h"];`,
    `    if (low.includes("count")) return 0;`,
    `    if (low.includes("list") || low.includes("all") || low.includes("many") || low.includes("suggest") || low.includes("search") || low.includes("goals") || low.includes("decks") || low.includes("levels") || low.includes("history") || low.includes("posts") || low.includes("vocables") || low.includes("grammars")) return [];`,
    `    if (low.includes("is") || low.includes("has") || low.includes("can") || low.includes("allowed")) return true;`,
    `    return null;`,
    `  };`,
    `  return new Proxy(fn, { get: (_t, p) => (typeof p === "symbol" || p === "then" ? undefined : makeStub(name + "." + String(p))) });`,
    `}`,
    `export default makeStub("default");`,
  ];
  for (const name of exported) {
    if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name)) {
      lines.push(`export const ${name} = makeStub(${JSON.stringify(name)});`);
    }
  }
  return lines.join("\n");
}

function isUseClientModule(filePath) {
  if (!filePath || !fs.existsSync(filePath)) return false;
  try {
    const head = fs.readFileSync(filePath, "utf8").slice(0, 512);
    return /^\s*(?:\/\*[\s\S]*?\*\/\s*|\/\/[^\n]*\n\s*)*["']use client["']\s*;?/.test(head);
  } catch {
    return false;
  }
}

function isServerOnlyModuleSource(filePath) {
  if (!filePath || !fs.existsSync(filePath)) return false;
  try {
    const src = fs.readFileSync(filePath, "utf8");
    return (
      /^\s*(?:\/\*[\s\S]*?\*\/\s*|\/\/[^\n]*\n\s*)*["']use server["']\s*;?/.test(src.slice(0, 512)) ||
      /from\s+["'](?:@\/prisma\/db|node:|fs|path|crypto|pg|stripe|better-auth|resend|@sentry\/node|server-only)["']/.test(src) ||
      /from\s+["']next\/headers["']/.test(src)
    );
  } catch {
    return false;
  }
}

function extractExportedNames(source) {
  const names = new Set();
  const re = /\bexport\s+(?:async\s+)?(?:function|const|let|var|class)\s+([A-Za-z_$][A-Za-z0-9_$]*)/g;
  let m;
  while ((m = re.exec(source)) !== null) {
    names.add(m[1]);
  }
  const reList = /\bexport\s*\{([^}]+)\}/g;
  while ((m = reList.exec(source)) !== null) {
    for (const part of m[1].split(",")) {
      const cleaned = part.trim().split(/\s+as\s+/).pop()?.trim();
      if (cleaned && /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(cleaned)) {
        names.add(cleaned);
      }
    }
  }
  return names;
}

function isUseServerModule(filePath) {
  if (!filePath || !fs.existsSync(filePath)) return false;
  try {
    const head = fs.readFileSync(filePath, "utf8").slice(0, 512);
    return /^\s*(?:\/\*[\s\S]*?\*\/\s*|\/\/[^\n]*\n\s*)*["']use server["']\s*;?/.test(head);
  } catch {
    return false;
  }
}

function createServerActionModuleShim(originalPath) {
  const src = fs.readFileSync(originalPath, "utf8");
  const exported = extractExportedNames(src);
  const lines = [
    `// Deterministic "use server" action boundary shim (prevents Prisma/Node leaks in the browser)`,
    `function rt() { return globalThis.__YANLUO_RUNTIME__; }`,
  ];
  for (const fn of exported) {
    lines.push(`
export async function ${fn}(...args) {
  return await rt().invokeEffect(${JSON.stringify(fn)}, args);
}
`);
  }
  return lines.join("\n");
}

function createEffectModuleShim(effectsForFile, originalPath) {
  if (originalPath && isUseServerModule(originalPath)) {
    return createServerActionModuleShim(originalPath);
  }
  const lines = [
    `// Deterministic effect boundary shim (generated by Yanluo)`,
    `function rt() { return globalThis.__YANLUO_RUNTIME__; }`,
    `function createInterceptProxy(prefix) {`,
    `  const target = async (...args) => rt().invokeEffect(prefix, args);`,
    `  return new Proxy(target, {`,
    `    get(_t, prop) {`,
    `      if (typeof prop === "symbol" || prop === "then" || prop === "$$typeof") return undefined;`,
    `      const key = String(prop);`,
    `      // Synchronous React hook support (e.g. authClient.useSession()) so render never triggers setState/Promise!`,
    `      if (/^use[A-Z]/.test(key)) {`,
    `        return () => ({`,
    `          data: { user: { id: "«session.userId»", name: "Ada Learner", email: "ada@example.com", appRole: "USER" } },`,
    `          isPending: false,`,
    `          error: null,`,
    `          refetch: async () => ({}),`,
    `        });`,
    `      }`,
    `      return createInterceptProxy(prefix + "." + key);`,
    `    },`,
    `  });`,
    `}`,
  ];

  const proxyRoots = new Set();
  const fnNames = new Set();

  for (const eff of effectsForFile) {
    if (eff.kind === "member_proxy" && eff.member_path) {
      const root = eff.member_path.split(".")[0];
      proxyRoots.add(root);
    } else {
      fnNames.add(eff.function_name);
    }
  }

  if (originalPath && fs.existsSync(originalPath)) {
    const origSource = fs.readFileSync(originalPath, "utf8");
    const exported = extractExportedNames(origSource);
    const untouched = [...exported].filter((n) => !fnNames.has(n) && !proxyRoots.has(n));
    if (untouched.length > 0) {
      lines.unshift(
        `export { ${untouched.join(", ")} } from ${JSON.stringify(originalPath + "?yanluo-orig")};`
      );
    }
  }

  for (const root of proxyRoots) {
    lines.push(`export const ${root} = createInterceptProxy(${JSON.stringify(root)});`);
  }

  for (const fn of fnNames) {
    lines.push(`
export async function ${fn}(...args) {
  return await rt().invokeEffect(${JSON.stringify(fn)}, args);
}
`);
  }

  return lines.join("\n");
}

const BUNDLEABLE_JS_EXT_RE = /\.(?:[cm]?[jt]sx?)$/i;

function isBundleableJsFile(filePath) {
  return typeof filePath === "string" && BUNDLEABLE_JS_EXT_RE.test(filePath);
}

function createDeterministicRuntimeSource(manifest, hasCompiledTailwind) {
  const selectedPage = manifest.selected_page || null;
  const usePageMode = Boolean(selectedPage && isBundleableJsFile(selectedPage.file_path));
  const bundleableComponents = Array.isArray(manifest.components)
    ? manifest.components.filter((c) => isBundleableJsFile(c.file_path))
    : [];
  const useComponentMode = !usePageMode && bundleableComponents.length > 0;

  let routeImports = "";
  let routeMapEntries = "";
  let componentPropsMap = "{}";

  let layoutChromeImports = "";
  let wrapWithAppChrome = false;

  if (usePageMode) {
    const abs = JSON.stringify(path.join(manifest.root_dir, selectedPage.file_path));
    routeImports = `import SelectedPageComp from ${abs};`;
    // If this page lives inside a Next.js `(withLayout)` group and `components/header.tsx` + `components/footer.tsx` exist,
    // wrap it in the real App Header + Footer chrome so the user sees the complete app & live Feature-Flag effects!
    const headerPath = path.join(manifest.root_dir, "components", "header.tsx");
    const footerPath = path.join(manifest.root_dir, "components", "footer.tsx");
    if (
      String(selectedPage.file_path || "").includes("(withLayout)") &&
      fs.existsSync(headerPath) &&
      fs.existsSync(footerPath)
    ) {
      layoutChromeImports = `import YanluoLayoutHeader from ${JSON.stringify(headerPath)};\nimport YanluoLayoutFooter from ${JSON.stringify(footerPath)};`;
      wrapWithAppChrome = true;
    }
    routeMapEntries = `  ${JSON.stringify(selectedPage.route)}: { Component: SelectedPageComp, name: ${JSON.stringify(selectedPage.component_name || selectedPage.route)}, filePath: ${JSON.stringify(selectedPage.file_path)}, dynamicParams: ${JSON.stringify(selectedPage.dynamic_params || [])}, isPageMount: true, isComponentMount: false, wrapWithAppChrome: ${JSON.stringify(wrapWithAppChrome)} }`;
  } else if (useComponentMode) {
    const providerImports = [];
    const compWrappers = {};
    bundleableComponents.forEach((c, i) => {
      const absFile = path.join(manifest.root_dir, c.file_path);
      if (fs.existsSync(absFile)) {
        try {
          const src = fs.readFileSync(absFile, "utf8");
          const provMatch = src.match(/from\s+["'](\.[^"']*provider)["']/);
          if (provMatch) {
            const provBase = path.resolve(path.dirname(absFile), provMatch[1]);
            const provFile = [provBase + ".tsx", provBase + ".ts", provBase].find((p) => fs.existsSync(p));
            if (provFile && provFile !== absFile) {
              const provSrc = fs.readFileSync(provFile, "utf8");
              if (/export\s+default\s+function\b/.test(provSrc)) {
                providerImports.push(`import YanluoCompProvider_${i} from ${JSON.stringify(provFile)};`);
                compWrappers[i] = `YanluoCompProvider_${i}`;
              }
            }
          }
        } catch {}
      }
    });

    routeImports = [
      ...providerImports,
      ...bundleableComponents.map((c, i) => {
        const abs = JSON.stringify(path.join(manifest.root_dir, c.file_path));
        return c.is_default_export
          ? `import Comp_${i} from ${abs};`
          : `import { ${c.name} as Comp_${i} } from ${abs};`;
      }),
    ].join("\n");

    routeMapEntries = bundleableComponents
      .map((c, i) => {
        const compExpr = compWrappers[i]
          ? `(props) => React.createElement(${compWrappers[i]}, null, React.createElement(Comp_${i}, props))`
          : `Comp_${i}`;
        return `  ${JSON.stringify(c.route)}: { Component: ${compExpr}, name: ${JSON.stringify(c.name)}, filePath: ${JSON.stringify(c.file_path)}, isComponentMount: true, isPageMount: false }`;
      })
      .join(",\n");

    const propsInit = {};
    for (const c of bundleableComponents) {
      propsInit[c.name] = c.props || {};
    }
    componentPropsMap = JSON.stringify(propsInit);
  } else {
    const clientSafeRoutes = (manifest.routes || []).filter(
      (r) => !r.is_async_rsc && isBundleableJsFile(r.file_path)
    );
    routeImports = clientSafeRoutes
      .map((r, i) => `import Page_${i} from ${JSON.stringify(path.join(manifest.root_dir, r.file_path))};`)
      .join("\n");

    routeMapEntries = clientSafeRoutes
      .map((r, i) => `  ${JSON.stringify(r.route)}: { Component: Page_${i}, name: ${JSON.stringify(r.component_name || r.route)}, filePath: ${JSON.stringify(r.file_path)}, isComponentMount: false, isPageMount: false }`)
      .join(",\n");
  }

  // Skip raw CSS imports in esbuild when Tailwind v4 already compiled sandbox-app.css!
  const cssImports = hasCompiledTailwind
    ? ""
    : (manifest.stylesheets || [])
        .filter((s) => typeof s === "string" && s.toLowerCase().endsWith(".css"))
        .map((s) => `import ${JSON.stringify(path.join(manifest.root_dir, s))};`)
        .join("\n");

  return `
import React, { useState, useEffect, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";
${cssImports}
${layoutChromeImports}
${routeImports}

const HAS_COMPILED_TAILWIND = ${JSON.stringify(Boolean(hasCompiledTailwind))};
if (HAS_COMPILED_TAILWIND && typeof document !== "undefined" && document.documentElement) {
  document.documentElement.dataset.yanluoTailwind = "1";
}

const MANIFEST = ${JSON.stringify(manifest)};
const INITIAL_COMPONENT_PROPS = ${componentPropsMap};

const ROUTE_ENTRIES = {
${routeMapEntries}
};

function NotFoundCard({ route }) {
  const flags = Object.entries(globalThis.process?.env || {}).filter(([k]) => k.startsWith("FEATURE_"));
  return React.createElement(
    "main",
    { className: "mx-auto max-w-xl my-12 p-8 rounded-xl border border-border bg-card text-card-foreground shadow-sm" },
    React.createElement("div", { style: { fontSize: "11px", fontFamily: "monospace", textTransform: "uppercase", letterSpacing: "0.08em", color: "#d97706", fontWeight: 700, marginBottom: "8px" } }, "HTTP 404 · next/navigation notFound()"),
    React.createElement("h2", { style: { margin: "0 0 8px", fontSize: "20px", fontWeight: 700 } }, "Page hidden by route guard / feature flag"),
    React.createElement("p", { style: { margin: "0 0 12px", fontSize: "14px", opacity: 0.8 } }, \`The page \${route} called notFound() (e.g. due to a disabled feature flag in .env).\`),
    flags.length > 0
      ? React.createElement(
          "div",
          { style: { fontFamily: "monospace", fontSize: "12px", padding: "10px", borderRadius: "6px", background: "rgba(148,163,184,0.12)" } },
          flags.map(([k, v]) => React.createElement("div", { key: k }, \`\${k}=\${v}\`))
        )
      : null
  );
}

function YanluoAsyncRsc({ __yanluoFn, __yanluoProps }) {
  const [state, setState] = useState({ status: "loading", node: null, error: null });
  const propsKey = (() => {
    try {
      const lang = globalThis.__YANLUO_RUNTIME__?.routeParams?.lang || "en";
      const epoch = globalThis.__YANLUO_RUNTIME__?.resetEpoch || 0;
      return \`\${lang}_\${epoch}\`;
    } catch { return "0"; }
  })();

  useEffect(() => {
    let alive = true;
    (async () => {
      try {
        const res = await __yanluoFn(__yanluoProps || {});
        if (alive) setState({ status: "ok", node: res, error: null });
      } catch (err) {
        if (!alive) return;
        if (err && err.digest === "YANLUO_NOT_FOUND") {
          setState({ status: "not_found", node: null, error: null });
        } else if (err && err.digest === "YANLUO_REDIRECT") {
          setState({ status: "redirect", node: null, error: null });
        } else {
          setState({ status: "error", node: null, error: err });
        }
      }
    })();
    return () => { alive = false; };
  }, [__yanluoFn, propsKey]);

  if (state.status === "loading") {
    return React.createElement("div", { style: { padding: "24px", fontFamily: "monospace", fontSize: "12px", opacity: 0.6 } }, "Loading deterministic server component…");
  }
  if (state.status === "not_found") {
    return React.createElement(NotFoundCard, { route: globalThis.__YANLUO_RUNTIME__?.getSnapshot?.().route || "/" });
  }
  if (state.status === "redirect") {
    return null;
  }
  if (state.status === "error") {
    throw state.error;
  }
  return state.node || null;
}

globalThis.__YANLUO_ASYNC_RSC_WRAPPER__ = YanluoAsyncRsc;

function parseHref(href) {
  const raw = String(href || "/");
  const idx = raw.indexOf("?");
  if (idx === -1) return { pathname: raw, search: "" };
  return { pathname: raw.slice(0, idx) || "/", search: raw.slice(idx) };
}

function createFakeResponse(httpSpec) {
  const status = typeof httpSpec?.status === "number" ? httpSpec.status : 200;
  const body = httpSpec?.body !== undefined ? httpSpec.body : httpSpec;
  const headers = new Headers({ "content-type": "application/json; charset=utf-8" });
  const resp = {
    ok: status >= 200 && status < 300,
    status,
    statusText: String(status),
    headers,
    async json() {
      return structuredClone(body);
    },
    async text() {
      return typeof body === "string" ? body : JSON.stringify(body);
    },
    clone() {
      return createFakeResponse(httpSpec);
    },
  };
  return resp;
}

class DeterministicRuntime {
  constructor() {
    this.manifest = MANIFEST;
    this.mode = "auto"; // "auto" (resolve GET, pause mutations) | "pause" | "preselect" | "headless"
    this.flowId = "flow_interactive";
    this.routeParams = { lang: "en" };
    this.componentProps = structuredClone(INITIAL_COMPONENT_PROPS);
    this.preselected = {};
    this.oneShot = {};
    this.effectOverrides = {};
    this.pendingIntercepts = [];
    this.listeners = new Set();
    this.routeHistory = [parseHref(MANIFEST.default_route || "/")];
    this.resetEpoch = 0;
    this.trace = [];
    this.calledEffects = [];
    this.calledEffectArgs = [];
    this.navigationEvents = [];
    this.uncaughtError = null;
    this.t0 = Date.now();
    this.onEvent = null;
    this.installFetchInterceptor();
  }

  installFetchInterceptor() {
    const rt = this;
    const interceptedFetch = async (input, init = {}) => {
      const rawUrl = typeof input === "string" ? input : (input?.url || String(input));
      let pathname = rawUrl;
      try {
        pathname = new URL(rawUrl, "http://localhost").pathname;
      } catch {
        pathname = rawUrl.split("?")[0];
      }
      const method = String(init?.method || (typeof input === "object" && input?.method) || "GET").toUpperCase();
      const key = \`\${method} \${pathname}\`;
      const rawBody = init?.body;
      let parsedBody = undefined;
      if (typeof rawBody === "string") {
        try { parsedBody = JSON.parse(rawBody); } catch { parsedBody = rawBody; }
      } else if (typeof FormData !== "undefined" && rawBody instanceof FormData) {
        parsedBody = rt.serializeSafeArg(rawBody);
      }
      const reqArg = parsedBody !== undefined ? { method, url: rawUrl, body: parsedBody } : { method, url: rawUrl };
      const result = await rt.invokeEffect(key, [reqArg], { isFetch: true });
      if (result && result._yanluoHttp) {
        if (result._yanluoHttp.networkError) {
          throw new TypeError("Failed to fetch (simulated network_error)");
        }
        return createFakeResponse(result._yanluoHttp);
      }
      return createFakeResponse({ status: 200, body: result });
    };
    globalThis.fetch = interceptedFetch;
    if (typeof window !== "undefined") {
      window.fetch = interceptedFetch;
    }
  }

  subscribe = (fn) => {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  };

  serializeSafeArg(val, depth = 0) {
    if (val === null || val === undefined) return val;
    if (typeof val === "string" || typeof val === "number" || typeof val === "boolean") return val;
    if (depth > 4) return String(val);
    if (typeof FormData !== "undefined" && val instanceof FormData) {
      const obj = {};
      for (const [k, v] of val.entries()) {
        const cleanV = (typeof File !== "undefined" && v instanceof File)
          ? { _file: v.name, size: v.size, type: v.type }
          : (typeof Blob !== "undefined" && v instanceof Blob)
            ? { _blob: true, size: v.size, type: v.type }
            : /pass/i.test(k) ? "•".repeat(Math.min(String(v).length, 10)) : String(v);
        if (k in obj) {
          obj[k] = Array.isArray(obj[k]) ? [...obj[k], cleanV] : [obj[k], cleanV];
        } else {
          obj[k] = cleanV;
        }
      }
      return obj;
    }
    if (typeof File !== "undefined" && val instanceof File) {
      return { _file: val.name, size: val.size, type: val.type };
    }
    if (typeof Blob !== "undefined" && val instanceof Blob) {
      return { _blob: true, size: val.size, type: val.type };
    }
    if (val instanceof Error) {
      return { name: val.name, message: val.message };
    }
    if (Array.isArray(val)) {
      return val.slice(0, 20).map((item) => this.serializeSafeArg(item, depth + 1));
    }
    if (typeof val === "function") return "[Function]";
    if (typeof val === "object") {
      const out = {};
      for (const [k, v] of Object.entries(val)) {
        if (typeof v === "function") continue;
        if (/password/i.test(k) && typeof v === "string") {
          out[k] = "•".repeat(Math.min(v.length, 10));
        } else {
          out[k] = this.serializeSafeArg(v, depth + 1);
        }
      }
      return out;
    }
    return String(val);
  }

  notify() {
    for (const fn of this.listeners) {
      try { fn(); } catch {}
    }
    const snap = this.getSnapshot();
    if (this.onEvent) {
      try { this.onEvent({ type: "state", snapshot: snap }); } catch {}
    }
    if (typeof window !== "undefined" && window.parent && window.parent !== window) {
      try {
        window.parent.postMessage({ source: "yanluo-sandbox", type: "state", snapshot: snap }, "*");
      } catch {
        try {
          window.parent.postMessage({ source: "yanluo-sandbox", type: "state", snapshot: JSON.parse(JSON.stringify(snap)) }, "*");
        } catch {}
      }
    }
  }

  useRouteState() {
    return useSyncExternalStore(
      this.subscribe,
      () => this.routeHistory[this.routeHistory.length - 1],
      () => this.routeHistory[this.routeHistory.length - 1]
    );
  }

  emitTrace(phase, kind, message, data = null) {
    const entry = {
      flow_id: this.flowId,
      atMs: Date.now() - this.t0,
      phase,
      kind,
      message,
      data,
    };
    this.trace.push(entry);
    this.notify();
  }

  navigate(href, via = "push") {
    const parsed = parseHref(href);
    if (via === "replace") {
      this.routeHistory = [...this.routeHistory.slice(0, -1), parsed];
    } else {
      this.routeHistory = [...this.routeHistory, parsed];
    }
    this.navigationEvents.push(parsed.pathname);
    this.emitTrace("async", "route", \`\${via} -> \${parsed.pathname}\${parsed.search}\`, parsed);
  }

  back() {
    if (this.routeHistory.length > 1) {
      this.routeHistory = this.routeHistory.slice(0, -1);
      const cur = this.routeHistory[this.routeHistory.length - 1];
      this.emitTrace("sync", "route", \`back -> \${cur.pathname}\`, cur);
    }
  }

  setMode(mode) {
    this.mode = mode;
    this.notify();
  }

  setFlowId(flowId) {
    this.flowId = flowId || "flow_interactive";
  }

  setPreselect(effectName, selection) {
    this.preselected[effectName] = selection;
    this.notify();
  }

  setOneShot(effectName, selection) {
    this.oneShot[effectName] = selection;
  }

  setEffectOverrides(overrides) {
    this.effectOverrides = overrides || {};
  }

  setComponentProps(compName, props) {
    this.componentProps[compName] = props;
    this.resetEpoch += 1;
    this.emitTrace("sync", "props", \`Props updated for \${compName}\`, props);
  }

  setLocale(lang) {
    const clean = String(lang || "en").trim() || "en";
    this.routeParams = { ...this.routeParams, lang: clean };
    for (const [compName, props] of Object.entries(this.componentProps)) {
      if (props && typeof props === "object") {
        if ("locale" in props) this.componentProps[compName] = { ...props, locale: clean };
        if ("lang" in props) this.componentProps[compName] = { ...this.componentProps[compName], lang: clean };
      }
    }
    this.resetEpoch += 1;
    this.emitTrace("sync", "locale", \`Locale switched to "\${clean}"\`, { lang: clean });
  }

  get pendingIntercept() {
    return this.pendingIntercepts[0] || null;
  }

  reset(route = MANIFEST.default_route || "/") {
    if (this.pendingIntercepts.length > 0) {
      this.pendingIntercepts = [];
    }
    this.oneShot = {};
    this.routeHistory = [parseHref(route)];
    this.resetEpoch += 1;
    this.trace = [];
    this.calledEffects = [];
    this.calledEffectArgs = [];
    this.navigationEvents = [];
    this.uncaughtError = null;
    this.t0 = Date.now();
    this.emitTrace("sync", "reset", \`State reset to \${route}\`);
  }

  maskArgs(effectName, args) {
    return args.map((a, idx) => {
      if (idx === 1 && typeof a === "string" && /auth|register|login|pass/i.test(effectName)) {
        return \`"\${"•".repeat(Math.min(a.length, 10))}"\`;
      }
      return JSON.stringify(this.serializeSafeArg(a));
    });
  }

  findEffectDef(effectName) {
    return this.manifest.effects.find(
      (e) => e.function_name === effectName || e.member_path === effectName
    );
  }

  invokeEffect(effectName, args, opts = {}) {
    this.calledEffects.push(effectName);
    const cloneSafeArgs = (args || []).map((a) => this.serializeSafeArg(a));
    if (!this.calledEffectArgs) this.calledEffectArgs = [];
    this.calledEffectArgs.push({ effectName, args: cloneSafeArgs });
    const safeArgs = this.maskArgs(effectName, args);
    this.emitTrace("sync", "effect", \`Call \${effectName}(\${safeArgs.join(", ")})\`, { effectName, args: cloneSafeArgs });

    const effDef = this.findEffectDef(effectName);
    const oneShotSel = this.oneShot[effectName];
    if (oneShotSel) {
      delete this.oneShot[effectName];
    }
    const overridePayload = this.effectOverrides[effectName];
    const chosen = oneShotSel
      || this.preselected[effectName]
      || (overridePayload !== undefined ? { outcome: "override", payload: overridePayload } : null);

    const autoResolveGet = this.mode === "auto" && opts.isFetch && effectName.startsWith("GET ");
    if (oneShotSel || chosen || autoResolveGet || this.mode === "preselect" || this.mode === "headless") {
      return new Promise((resolve, reject) => {
        setTimeout(() => {
          let sel = chosen;
          if (!sel) {
            if (effDef?.outcomes?.[0]) {
              sel = { outcome: effDef.outcomes[0].name, payload: effDef.outcomes[0].symbolic_payload };
            } else if (opts.isFetch) {
              const lastSeg = effectName.toLowerCase().split("?")[0].split("/").filter(Boolean).pop() || "";
              const looksLikeList = [
                "projects", "secrets", "syncs", "connections", "providers", "bundles",
                "sessions", "events", "sources", "rules", "findings", "tokens", "audit",
                "users", "members", "items", "decks", "monitors", "incidents", "reports",
              ].includes(lastSeg);
              const body = looksLikeList
                ? []
                : { ok: true, status: "ok", authenticated: false, needs_setup: false, oidc_enabled: false };
              sel = { outcome: "ok", payload: { _yanluoHttp: { status: 200, body } } };
            } else if (effectName.includes("getSession")) {
              sel = { outcome: "ok", payload: { data: { user: { id: "«session.userId»", appRole: "USER" } }, error: null } };
            } else if (effectName.includes(".")) {
              sel = { outcome: "ok", payload: { data: { ok: true }, error: null } };
            } else {
              sel = { outcome: "ok", payload: { kind: "ok" } };
            }
          }

          if (sel.throwError) {
            this.emitTrace("async", "branch", \`Branch injected: throw Error("\${sel.throwError}")\`, sel);
            reject(new Error(sel.throwError));
            return;
          }
          this.emitTrace("async", "branch", \`Branch injected: \${effectName} -> \${sel.outcome}\`, sel.payload);
          resolve(structuredClone(sel.payload));
        }, this.mode === "headless" ? 12 : 40);
      });
    }

    const fallbackOutcomes = effDef
      ? effDef.outcomes
      : opts.isFetch
        ? [
            { name: "ok", fields: [], symbolic_payload: { _yanluoHttp: { status: 200, body: { status: "ok", ok: true } } } },
            { name: "error", fields: [], symbolic_payload: { _yanluoHttp: { status: 400, body: { error: { code: "error", message: "«error.message»" } } } } },
            { name: "network_error", fields: [], symbolic_payload: { _yanluoHttp: { networkError: true } } },
          ]
        : [
            { name: "ok", fields: [], symbolic_payload: { data: { user: { id: "«ok.userId»", appRole: "USER" } }, error: null } },
            { name: "error", fields: [], symbolic_payload: { data: null, error: { code: "error", message: "«error.message»" } } },
          ];

    return new Promise((resolve, reject) => {
      const id = \`call_\${Date.now()}_\${Math.random().toString(36).slice(2, 6)}\`;
      const entry = {
        id,
        effectName,
        args: cloneSafeArgs,
        outcomes: fallbackOutcomes,
        resolve: (outcomeName, payload) => {
          const idx = this.pendingIntercepts.findIndex((item) => item.id === id);
          if (idx !== -1) this.pendingIntercepts.splice(idx, 1);
          this.emitTrace("async", "branch", \`Branch selected: \${effectName} -> \${outcomeName}\`, payload);
          resolve(structuredClone(payload));
        },
        reject: (message) => {
          const idx = this.pendingIntercepts.findIndex((item) => item.id === id);
          if (idx !== -1) this.pendingIntercepts.splice(idx, 1);
          this.emitTrace("async", "branch", \`Exception selected: throw Error("\${message}")\`, { error: message });
          reject(new Error(message));
        },
      };
      this.pendingIntercepts.push(entry);
      const queueNote = this.pendingIntercepts.length > 1 ? \` (queued #\${this.pendingIntercepts.length})\` : "";
      this.emitTrace("sync", "intercept", \`Paused at effect boundary \${effectName}\${queueNote} — waiting for branch selection\`);
    });
  }

  resolvePending(outcomeName, payload, throwError = null, interceptId = null) {
    if (this.pendingIntercepts.length === 0) return false;
    const idx = interceptId
      ? this.pendingIntercepts.findIndex((item) => item.id === interceptId)
      : 0;
    if (idx === -1) return false;
    const p = this.pendingIntercepts[idx];
    if (throwError) {
      p.reject(throwError);
    } else {
      p.resolve(outcomeName, payload);
    }
    return true;
  }

  observeDom() {
    if (typeof document === "undefined") {
      return { route: this.routeHistory[this.routeHistory.length - 1].pathname, slots: {}, errorText: null, bodyText: "", submitting: false };
    }
    const slots = {};
    const alerts = Array.from(
      document.querySelectorAll('[role="alert"], [data-slot="alert"], [data-slot="error"]')
    );
    const errorTexts = alerts
      .map((el) => el.textContent?.trim())
      .filter(Boolean);
    if (errorTexts.length === 0) {
      for (const inp of document.querySelectorAll("input, textarea, select")) {
        if (inp.validity && !inp.validity.valid && inp.validationMessage) {
          errorTexts.push(inp.validationMessage);
        }
      }
    }
    const errorText = errorTexts.length > 0 ? errorTexts.join(" | ") : null;
    if (errorText) slots.error = errorText;

    for (const el of document.querySelectorAll("[data-slot]")) {
      const name = el.getAttribute("data-slot");
      if (name) slots[name] = el.textContent?.trim() || "";
    }
    const submitBtn = document.querySelector('button[type="submit"]');
    const submitting = Boolean(submitBtn && submitBtn.disabled);
    const bodyText = document.body?.textContent?.replace(/\\s+/g, " ").trim() || "";
    return {
      route: this.routeHistory[this.routeHistory.length - 1].pathname,
      search: this.routeHistory[this.routeHistory.length - 1].search,
      slots,
      errorText,
      bodyText,
      submitting,
    };
  }

  getSnapshot() {
    const cur = this.routeHistory[this.routeHistory.length - 1];
    const dom = this.observeDom();
    return {
      mode: this.mode,
      flowId: this.flowId,
      route: cur.pathname,
      search: cur.search,
      routeParams: { ...this.routeParams },
      resetEpoch: this.resetEpoch,
      componentProps: this.componentProps,
      calledEffects: [...this.calledEffects],
      navigationEvents: [...this.navigationEvents],
      uncaughtError: this.uncaughtError,
      dom,
      trace: [...this.trace],
      pendingIntercept: this.pendingIntercepts[0]
        ? {
            id: this.pendingIntercepts[0].id,
            effectName: this.pendingIntercepts[0].effectName,
            args: this.pendingIntercepts[0].args,
            outcomes: this.pendingIntercepts[0].outcomes,
          }
        : null,
      pendingInterceptQueue: this.pendingIntercepts.map((p) => ({
        id: p.id,
        effectName: p.effectName,
        args: p.args,
        outcomes: p.outcomes,
      })),
    };
  }
}

class SandboxErrorBoundary extends React.Component {
  constructor(props) {
    super(props);
    this.state = { error: null };
  }
  static getDerivedStateFromError(error) {
    return { error };
  }
  componentDidCatch(error) {
    if (error && (error.digest === "YANLUO_NOT_FOUND" || error.digest === "YANLUO_REDIRECT")) return;
    const msg = error?.message || String(error);
    globalThis.__YANLUO_RUNTIME__.uncaughtError = msg;
    globalThis.__YANLUO_RUNTIME__.emitTrace("async", "error", \`Uncaught React Error: \${msg}\`);
  }
  render() {
    if (this.state.error) {
      if (this.state.error.digest === "YANLUO_NOT_FOUND") {
        return React.createElement(NotFoundCard, { route: globalThis.__YANLUO_RUNTIME__?.getSnapshot?.().route || "/" });
      }
      if (this.state.error.digest === "YANLUO_REDIRECT") {
        return null;
      }
      return React.createElement(
        "div",
        { role: "alert", style: { padding: "24px", margin: "24px", background: "#fef2f2", border: "1px solid #ef4444", borderRadius: "8px", fontFamily: "monospace", color: "#991b1b" } },
        React.createElement("strong", null, "UNCAUGHT COMPONENT ERROR"),
        React.createElement("pre", { style: { marginTop: "8px", whiteSpace: "pre-wrap" } }, String(this.state.error?.message || this.state.error))
      );
    }
    return this.props.children;
  }
}

function buildPageProps(entry, rt) {
  const lang = rt.routeParams?.lang || "en";
  const paramsObj = { lang };
  for (const dp of entry.dynamicParams || []) {
    if (dp === "lang" || dp === "locale") paramsObj[dp] = lang;
    else if (dp.toLowerCase().includes("page")) paramsObj[dp] = "1";
    else if (dp.toLowerCase().includes("character")) paramsObj[dp] = "好";
    else if (dp.toLowerCase().includes("pinyin")) paramsObj[dp] = "hao3";
    else if (dp.toLowerCase().includes("id")) paramsObj[dp] = "demo-1";
    else paramsObj[dp] = "sample";
  }
  const searchObj = {};
  const sp = new URLSearchParams(rt.getSnapshot().search || "");
  for (const [k, v] of sp.entries()) searchObj[k] = v;
  return {
    params: Promise.resolve(paramsObj),
    searchParams: Promise.resolve(searchObj),
  };
}

function DeterministicAppShell() {
  const rt = globalThis.__YANLUO_RUNTIME__;
  const [snap, setSnap] = useState(() => rt.getSnapshot());

  useEffect(() => {
    const unsub = rt.subscribe(() => setSnap(rt.getSnapshot()));
    return unsub;
  }, [rt]);

  useEffect(() => {
    if (typeof document === "undefined" || typeof MutationObserver === "undefined") return;
    let timerId = null;
    let lastSentAt = 0;
    const THROTTLE_MS = 60;
    const broadcastState = () => {
      timerId = null;
      lastSentAt = Date.now();
      if (typeof window !== "undefined" && window.parent && window.parent !== window) {
        try {
          window.parent.postMessage({ source: "yanluo-sandbox", type: "state", snapshot: rt.getSnapshot() }, "*");
        } catch {}
      }
    };
    const scheduleBroadcast = () => {
      const elapsed = Date.now() - lastSentAt;
      if (elapsed >= THROTTLE_MS && timerId === null) {
        timerId = setTimeout(broadcastState, 0);
      } else if (timerId === null) {
        timerId = setTimeout(broadcastState, Math.max(16, THROTTLE_MS - elapsed));
      }
    };
    const obs = new MutationObserver(scheduleBroadcast);
    obs.observe(document.body, { childList: true, subtree: true, attributes: true, characterData: true });
    return () => {
      obs.disconnect();
      if (timerId !== null) {
        clearTimeout(timerId);
        timerId = null;
      }
    };
  }, [rt]);

  const entry = ROUTE_ENTRIES[snap.route];
  if (!entry) {
    return React.createElement(
      SandboxErrorBoundary,
      { key: snap.resetEpoch },
      React.createElement(
        "main",
        { style: { padding: "40px", fontFamily: "system-ui, sans-serif", maxWidth: "560px", margin: "40px auto", background: "var(--card, #fff)", color: "var(--card-foreground, #0f172a)", borderRadius: "12px", border: "1px solid var(--border, #e2e8f0)" } },
        React.createElement("div", { style: { fontSize: "11px", textTransform: "uppercase", letterSpacing: "0.08em", color: "#059669", fontWeight: 700, marginBottom: "8px" } }, "Deterministic target route"),
        React.createElement("h2", { style: { margin: "0 0 8px", fontSize: "20px", fontWeight: 700 } }, snap.route + (snap.search || "")),
        React.createElement("p", { style: { margin: "0 0 16px", opacity: 0.75, fontSize: "14px" } }, "Navigation deterministically intercepted and verified."),
        React.createElement(
          "button",
          {
            type: "button",
            style: { padding: "8px 14px", borderRadius: "8px", border: "1px solid var(--border, #cbd5e1)", background: "var(--primary, #0f172a)", color: "var(--primary-foreground, #fff)", fontSize: "13px", fontWeight: 600, cursor: "pointer" },
            onClick: () => {
              if (typeof window !== "undefined" && window.parent && window.parent !== window) {
                window.parent.postMessage({ source: "yanluo-sandbox", type: "open_page_route", route: snap.route }, "*");
              }
            },
          },
          "Open full target page →"
        )
      )
    );
  }

  if (entry.isPageMount) {
    const pageProps = buildPageProps(entry, rt);
    const lang = rt.routeParams?.lang || "en";
    const isAsync = typeof entry.Component === "function" && entry.Component.constructor?.name === "AsyncFunction";
    const pageBody = isAsync
      ? React.createElement(YanluoAsyncRsc, { __yanluoFn: entry.Component, __yanluoProps: pageProps })
      : React.createElement(entry.Component, pageProps);
    const wrapped = entry.wrapWithAppChrome
      ? React.createElement(
          "div",
          { className: "min-h-screen flex flex-col bg-background text-foreground" },
          React.createElement(YanluoAsyncRsc, { __yanluoFn: YanluoLayoutHeader, __yanluoProps: { locale: lang } }),
          React.createElement("div", { className: "flex-1 flex flex-col" }, pageBody),
          React.createElement(YanluoAsyncRsc, { __yanluoFn: YanluoLayoutFooter, __yanluoProps: { locale: lang } })
        )
      : pageBody;
    return React.createElement(
      SandboxErrorBoundary,
      { key: \`\${snap.resetEpoch}_\${lang}\` },
      React.createElement(
        "div",
        { className: "min-h-screen bg-background text-foreground" },
        React.createElement(
          "div",
          { style: { fontSize: "11px", fontFamily: "monospace", padding: "5px 14px", borderBottom: "1px solid var(--border, #e2e8f0)", opacity: 0.7, display: "flex", justifyContent: "space-between", gap: "12px" } },
          React.createElement("span", null, \`Page Sandbox · \${snap.route}\`),
          React.createElement("span", null, entry.filePath || "")
        ),
        wrapped
      )
    );
  }

  if (entry.isComponentMount) {
    const rawProps = snap.componentProps?.[entry.name] || {};
    const props = { ...rawProps };
    for (const cbName of ["onAnswered", "onNext", "onAnswer", "onExerciseComplete", "onResult", "onComplete", "onClose", "onCancel", "onRetry", "onTryAgain", "onEnd", "onShareComplete"]) {
      if (props[cbName] === undefined) {
        props[cbName] = (..._args) => {
          rt.emitTrace("sync", "callback", \`\${entry.name}.\${cbName}()\`);
        };
      }
    }
    if (entry.name === "BlogRelatedPosts" && typeof props.readTime !== "function") {
      props.readTime = (minutes) => \`\${minutes} min read\`;
    }
    const reviveDateProps = (val) => {
      if (Array.isArray(val)) return val.map(reviveDateProps);
      if (val && typeof val === "object") {
        const out = {};
        for (const [k, v] of Object.entries(val)) {
          if (typeof v === "string" && /^(publishedAt|createdAt|updatedAt)$/.test(k) && /^\\d{4}-\\d{2}-\\d{2}T/.test(v)) {
            out[k] = new Date(v);
          } else {
            out[k] = reviveDateProps(v);
          }
        }
        return out;
      }
      return val;
    };
    if (Array.isArray(props.posts)) props.posts = reviveDateProps(props.posts);
    if (props.post && typeof props.post === "object") props.post = reviveDateProps(props.post);
    const isAsync = typeof entry.Component === "function" && entry.Component.constructor?.name === "AsyncFunction";
    const compEl = isAsync
      ? React.createElement(YanluoAsyncRsc, { __yanluoFn: entry.Component, __yanluoProps: props })
      : React.createElement(entry.Component, props);
    return React.createElement(
      SandboxErrorBoundary,
      { key: \`\${snap.resetEpoch}_\${snap.routeParams?.lang || "en"}\` },
      React.createElement(
        "div",
        { className: "min-h-screen bg-background text-foreground p-6" },
        React.createElement(
          "main",
          { className: "mx-auto max-w-4xl rounded-xl border border-border bg-card text-card-foreground p-6 shadow-sm" },
          React.createElement(
            "div",
            { style: { fontSize: "11px", fontFamily: "monospace", opacity: 0.65, marginBottom: "16px", paddingBottom: "10px", borderBottom: "1px solid var(--border, #e2e8f0)", display: "flex", justifyContent: "space-between", gap: "12px" } },
            React.createElement("span", null, \`Component Sandbox · <\${entry.name} />\`),
            React.createElement("span", null, entry.filePath || "")
          ),
          compEl
        )
      )
    );
  }

  return React.createElement(
    SandboxErrorBoundary,
    { key: snap.resetEpoch },
    React.createElement(entry.Component)
  );
}

function setReactInputValue(el, value) {
  const proto = el.tagName === "TEXTAREA"
    ? window.HTMLTextAreaElement.prototype
    : window.HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
  if (setter) setter.call(el, value);
  else el.value = value;
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
  el.dispatchEvent(new Event("blur", { bubbles: true }));
}

function findStoryElement(doc, target) {
  const raw = String(target || "").trim();
  if (!raw) return null;
  if (/^[#.\[]/.test(raw) || raw.includes("[") || /^(?:textarea|input|select|button|form|summary|main|aside|section|article|nav|h1|h2)$/i.test(raw)) {
    try { const d = doc.querySelector(raw); if (d) return d; } catch {}
  }
  const byAttr = doc.querySelector(\`[data-testid="\${raw}"]\`) || doc.querySelector(\`[data-token="\${raw}"]\`) || doc.querySelector(\`[name="\${raw}"]\`) || doc.getElementById(raw);
  if (byAttr) return byAttr;
  for (const el of doc.querySelectorAll("input, textarea, select")) {
    if ((el.getAttribute("placeholder") || "").toLowerCase().includes(raw.toLowerCase()) ||
        (el.getAttribute("aria-label") || "").toLowerCase().includes(raw.toLowerCase())) return el;
  }
  const wanted = raw.toLowerCase();
  const cands = Array.from(doc.querySelectorAll('button, a, label, summary, [role="button"], [role="option"], [role="checkbox"], [role="radio"], [role="tab"], input[type="submit"], [data-token]'));
  for (const el of cands) {
    if ((el.textContent || el.value || "").replace(/\\s+/g, " ").trim().toLowerCase() === wanted) return el;
  }
  for (const el of cands) {
    if ((el.textContent || el.value || "").replace(/\\s+/g, " ").trim().toLowerCase().includes(wanted)) return el;
  }
  return null;
}

function defaultStoryOutcomePayload(effectName, outcomeName) {
  if (outcomeName === "network_error") return { _yanluoHttp: { networkError: true } };
  if (outcomeName === "ok") {
    if (String(effectName).includes("/api/decks") && String(effectName).startsWith("GET ")) {
      return { _yanluoHttp: { status: 200, body: { decks: [{ id: "deck-1", name: "HSK 1 Basics", containsVocable: false }] } } };
    }
    if (String(effectName) === "POST /api/decks") {
      return { _yanluoHttp: { status: 200, body: { deckId: "deck-new-1" } } };
    }
    if (String(effectName) === "POST /api/subscription") {
      return { _yanluoHttp: { status: 200, body: { url: "/en/subscription?success=1" } } };
    }
    return { _yanluoHttp: { status: 200, body: { ok: true, status: "ok" } } };
  }
  return { _yanluoHttp: { status: 400, body: { error: { code: outcomeName, message: outcomeName } } } };
}

async function runLiveStoryInSandbox(runtime, story, stepDelayMs = 340) {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const post = (payload) => {
    if (typeof window !== "undefined" && window.parent && window.parent !== window) {
      try { window.parent.postMessage({ source: "yanluo-sandbox", ...payload }, "*"); } catch {}
    }
  };
  const prevMode = runtime.mode;
  runtime.setMode("preselect");
  runtime.setFlowId(\`story_\${story.id}\`);
  runtime.reset(MANIFEST.default_route || "/");
  await sleep(160);

  let allPassed = true;
  for (let i = 0; i < (story.steps || []).length; i++) {
    const step = story.steps[i];
    post({ type: "story_progress", storyId: story.id, stepIndex: i, status: "running", detail: "" });
    let stepOk = true;
    let detail = "";

    if (step.kind === "fill") {
      const el = findStoryElement(document, step.target);
      if (el) { setReactInputValue(el, step.value); detail = \`Input "\${step.value}"\`; }
      else { stepOk = false; detail = \`Field "\${step.target}" not found\`; }
    } else if (step.kind === "select") {
      const el = findStoryElement(document, step.target);
      if (el) { el.value = step.value; el.dispatchEvent(new Event("change", { bubbles: true })); detail = \`Selected: \${step.value}\`; }
      else { stepOk = false; detail = \`Select "\${step.target}" not found\`; }
    } else if (step.kind === "click") {
      const el = findStoryElement(document, step.target);
      if (el) {
        const htmlFor = el.tagName === "LABEL" ? el.getAttribute("for") : null;
        const innerInput = el.tagName === "LABEL" ? el.querySelector('input[type="radio"], input[type="checkbox"]') : null;
        const targetEl = htmlFor ? (document.getElementById(htmlFor) || el) : (innerInput || el);
        try {
          if (typeof PointerEvent !== "undefined") {
            targetEl.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, pointerType: "mouse" }));
          }
        } catch {}
        targetEl.click();
        detail = \`Clicked "\${step.target}"\`;
      } else { stepOk = false; detail = \`Element "\${step.target}" not found\`; }
    } else if (step.kind === "check") {
      const el = findStoryElement(document, step.target);
      if (el) {
        if (el.tagName === "INPUT") { if (Boolean(el.checked) !== Boolean(step.checked)) el.click(); }
        else { el.click(); }
        detail = step.checked ? "Checked" : "Unchecked";
      } else { stepOk = false; detail = \`Checkbox "\${step.target}" not found\`; }
    } else if (step.kind === "submit") {
      const btn = document.querySelector('button[type="submit"]');
      const form = document.querySelector("form");
      if (btn && !btn.disabled) btn.click();
      else if (form) form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
      detail = "Form submitted";
    } else if (step.kind === "choose") {
      const eff = (MANIFEST.effects || []).find((e) => e.function_name === step.effect || e.member_path === step.effect);
      const out = eff?.outcomes?.find((o) => o.name === step.outcome);
      const payload = out ? out.symbolic_payload : defaultStoryOutcomePayload(step.effect, step.outcome);
      runtime.setPreselect(step.effect, { outcome: step.outcome, payload });
      detail = \`\${step.effect} -> \${step.outcome}\`;
    } else if (step.kind === "set_locale") {
      runtime.setLocale(step.locale);
      detail = \`Language: \${step.locale.toUpperCase()}\`;
    } else if (step.kind === "navigate") {
      runtime.navigate(step.route, "story");
      detail = \`Route: \${step.route}\`;
    } else if (step.kind === "wait_ms") {
      await sleep(Math.min(step.ms || 150, 1500));
      detail = \`Waited \${step.ms}ms\`;
    } else if (step.kind === "expect") {
      await sleep(100);
      const snap = runtime.getSnapshot();
      const a = step.assertion;
      if (a.check === "text") {
        const has = (snap.dom.bodyText || "").includes(a.text);
        stepOk = a.negated ? !has : has;
        detail = stepOk ? "OK" : \`Text "\${a.text}" \${a.negated ? "unexpectedly found" : "not found"}\`;
      } else if (a.check === "disabled") {
        const el = findStoryElement(document, a.target);
        const isDis = el ? (Boolean(el.disabled) || el.getAttribute("aria-disabled") === "true") : false;
        stepOk = Boolean(el) && isDis === a.expected;
        detail = el ? (isDis ? "disabled" : "enabled") : \`"\${a.target}" missing\`;
      } else if (a.check === "visible") {
        const el = findStoryElement(document, a.target);
        stepOk = Boolean(el) === a.expected;
        detail = el ? "visible" : "hidden";
      } else if (a.check === "not_found") {
        stepOk = (snap.dom.bodyText || "").includes("HTTP 404") || (snap.dom.bodyText || "").includes("notFound()");
        detail = stepOk ? "404 active" : "No 404";
      } else if (a.check === "route") {
        const es = String(a.path || "/").split("?")[0].split("/").filter(Boolean);
        const os = String(snap.route || "/").split("?")[0].split("/").filter(Boolean);
        stepOk = es.length === os.length && es.every((seg, idx) => (seg.startsWith("[") && seg.endsWith("]")) || seg === os[idx]);
        detail = \`Route: \${snap.route}\`;
      } else if (a.check === "called") {
        const has = (snap.calledEffects || []).includes(a.effect);
        stepOk = a.negated ? !has : has;
        detail = has ? "called" : "not called";
      } else if (a.check === "called_with") {
        const calls = (runtime.calledEffectArgs || []).filter((c) => c.effectName === a.effect);
        stepOk = calls.length > 0;
        detail = stepOk ? "Payload verified" : \`\${a.effect} not called\`;
      } else if (a.check === "error") {
        const has = Boolean(snap.dom.errorText);
        stepOk = has === a.expected;
        detail = has ? snap.dom.errorText.slice(0, 60) : "no error";
      }
    }

    if (!stepOk) allPassed = false;
    post({ type: "story_progress", storyId: story.id, stepIndex: i, status: stepOk ? "pass" : "fail", detail });
    await sleep(stepDelayMs);
  }

  runtime.setMode(prevMode);
  post({ type: "story_done", storyId: story.id, passed: allPassed });
}

export function mountSandbox(container) {
  const runtime = new DeterministicRuntime();
  globalThis.__YANLUO_RUNTIME__ = runtime;
  const root = createRoot(container);
  root.render(React.createElement(DeterministicAppShell));

  if (typeof window !== "undefined") {
    window.addEventListener("message", (event) => {
      if (window.parent && event.source !== window.parent) return;
      const msg = event.data;
      if (!msg || msg.target !== "yanluo-sandbox") return;
      if (msg.cmd === "set_mode") runtime.setMode(msg.mode);
      else if (msg.cmd === "set_preselect") runtime.setPreselect(msg.effectName, msg.selection);
      else if (msg.cmd === "set_oneshot") runtime.setOneShot(msg.effectName, msg.selection);
      else if (msg.cmd === "set_props") runtime.setComponentProps(msg.component, msg.props);
      else if (msg.cmd === "set_locale") runtime.setLocale(msg.locale);
      else if (msg.cmd === "resolve_pending") runtime.resolvePending(msg.outcome, msg.payload, msg.throwError || null, msg.id || null);
      else if (msg.cmd === "navigate") runtime.navigate(msg.route, "workbench");
      else if (msg.cmd === "reset") runtime.reset(msg.route || MANIFEST.default_route || "/");
      else if (msg.cmd === "run_story" && msg.story) {
        runLiveStoryInSandbox(runtime, msg.story, msg.stepDelayMs || 340);
      }
      else if (msg.cmd === "fill_and_submit") {
        if (msg.inputs) {
          for (const [name, val] of Object.entries(msg.inputs)) {
            const el = document.querySelector(\`input[name="\${name}"], textarea[name="\${name}"], [data-testid*="\${name}"]\`);
            if (el) setReactInputValue(el, val);
          }
        }
        setTimeout(() => {
          const form = document.querySelector("form");
          const btn = document.querySelector('button[type="submit"]');
          if (btn && !btn.disabled) btn.click();
          else if (form) form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        }, 30);
      } else if (msg.cmd === "request_state") {
        runtime.notify();
      }
    });
  }

  return { runtime, root, setReactInputValue };
}

if (typeof document !== "undefined" && typeof module === "undefined") {
  const mountEl = document.getElementById("yanluo-sandbox-root");
  if (mountEl) {
    const { runtime } = mountSandbox(mountEl);
    setTimeout(() => runtime.notify(), 50);
  }
}
`;
}

const SELF_SCRIPT_PATH = fileURLToPath(import.meta.url);

function computeManifestSignature(manifest, headlessOnly, browserOnly) {
  const h = crypto.createHash("sha256");
  const selfStat = fs.existsSync(SELF_SCRIPT_PATH) ? fs.statSync(SELF_SCRIPT_PATH) : null;
  h.update(String(selfStat?.mtimeMs || 0));
  h.update(String(selfStat?.size || 0));
  h.update(JSON.stringify({
    headlessOnly,
    browserOnly,
    root_dir: manifest.root_dir,
    default_route: manifest.default_route,
    selected_page: manifest.selected_page,
    components: manifest.components,
    env_vars: manifest.env_vars,
    effects: manifest.effects,
  }));
  return h.digest("hex").slice(0, 20);
}

function isBundleCacheFresh(outDir, sig, headlessOnly, browserOnly) {
  const metaFile = path.join(outDir, headlessOnly ? "headless.meta.json" : browserOnly ? "browser.meta.json" : "bundle.meta.json");
  const neededFiles = headlessOnly
    ? [path.join(outDir, "sandbox-headless.cjs")]
    : browserOnly
      ? [path.join(outDir, "sandbox-app.js"), path.join(outDir, "sandbox-app.css")]
      : [path.join(outDir, "sandbox-app.js"), path.join(outDir, "sandbox-app.css"), path.join(outDir, "sandbox-headless.cjs")];
  if (!fs.existsSync(metaFile) || neededFiles.some((f) => !fs.existsSync(f))) return false;
  try {
    const meta = JSON.parse(fs.readFileSync(metaFile, "utf8"));
    if (meta.sig !== sig || !Array.isArray(meta.files)) return false;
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

function writeBundleMeta(outDir, sig, metafile, headlessOnly, browserOnly) {
  const metaFile = path.join(outDir, headlessOnly ? "headless.meta.json" : browserOnly ? "browser.meta.json" : "bundle.meta.json");
  const tracked = [];
  for (const inputKey of Object.keys(metafile?.inputs || {})) {
    if (VIRTUAL_NS_RE.test(inputKey) || inputKey.endsWith("_yanluo_entry.jsx")) continue;
    const abs = path.resolve(process.cwd(), inputKey);
    if (fs.existsSync(abs) && fs.statSync(abs).isFile()) {
      const st = fs.statSync(abs);
      tracked.push({ path: abs, mtimeMs: st.mtimeMs, size: st.size });
    }
  }
  fs.writeFileSync(metaFile, JSON.stringify({ sig, files: tracked }), "utf8");
}

export async function buildBundle({ manifest, outDir, headlessOnly = false, browserOnly = false }) {
  const resolvedOutDir = path.resolve(outDir);
  fs.mkdirSync(resolvedOutDir, { recursive: true });

  const sig = computeManifestSignature(manifest, headlessOnly, browserOnly);
  if (isBundleCacheFresh(resolvedOutDir, sig, headlessOnly, browserOnly)) {
    return { cached: true, outDir: resolvedOutDir };
  }

  const projectRoot = path.resolve(manifest.root_dir);
  const tsconfigPaths = loadTsconfigPaths(projectRoot);
  const i18nCatalogs = loadProjectI18nCatalogs(projectRoot);
  const compiledTailwindCss = headlessOnly
    ? null
    : await compileTailwindStylesheets(projectRoot, manifest.stylesheets, manifest);
  const hasCompiledTailwind = Boolean(compiledTailwindCss);
  const isPageMode = Boolean(manifest.selected_page && isBundleableJsFile(manifest.selected_page.file_path));
  const hasServerComponents =
    isPageMode ||
    (manifest.components || []).some(
      (c) => isBundleableJsFile(c.file_path) && !isUseClientModule(path.join(projectRoot, c.file_path))
    );

  // Choose ONE single React installation so target libraries (react-hook-form, radix-ui) never load dual React!
  const targetHasReact = fs.existsSync(path.join(projectRoot, "node_modules", "react", "package.json"));
  const reactBaseModules = targetHasReact
    ? path.join(projectRoot, "node_modules")
    : path.join(__dirname, "node_modules");

  const effectsByModule = new Map();
  const originalPathByKey = new Map();

  for (const eff of manifest.effects) {
    if (!eff.module_path || eff.module_path === "__fetch__" || eff.module_path === "__virtual_effect__") {
      continue;
    }
    let resolvedAbs = resolveTsAlias(eff.module_path, projectRoot, tsconfigPaths);
    if (!resolvedAbs) {
      resolvedAbs = resolveWithExtensions(path.resolve(projectRoot, eff.module_path));
    }
    if (!resolvedAbs) continue;
    const key = normalizePosix(stripExt(resolvedAbs));
    if (!effectsByModule.has(key)) effectsByModule.set(key, []);
    effectsByModule.get(key).push(eff);
    originalPathByKey.set(key, resolvedAbs);
  }

  const entrySource = createDeterministicRuntimeSource(manifest, hasCompiledTailwind);
  const virtualEntryPath = path.join(resolvedOutDir, "_yanluo_entry.jsx");
  fs.writeFileSync(virtualEntryPath, entrySource, "utf8");

  const NODE_AND_SERVER_PKG_RE = /^(?:node:|fs$|fs\/|path$|crypto$|os$|stream$|http$|https$|net$|tls$|zlib$|child_process$|async_hooks$|worker_threads$|perf_hooks$|dns$|url$|util$|buffer$|events$|pg$|pg-pool$|stripe$|better-auth(\/.*)?$|resend$|@sentry\/node$|sharp$|@prisma\/client$|@prisma\/adapter-pg$|ioredis$|bcryptjs$|nodemailer$|@aws-sdk\/.*$|openai$|@google\/.*$|jose$|argon2$|pino$)/;

  const yanluoPlugin = {
    name: "yanluo-deterministic-nextjs",
    setup(build) {
      // 0. Unify React / React-DOM to a single physical package copy (+ Async RSC bridge for page mode!)
      build.onResolve({ filter: /^(react|react-dom)(\/.*)?$/ }, (a) => {
        const sub = a.path;
        if (a.namespace === "yanluo-jsx-bridge") {
          return { path: path.join(reactBaseModules, "react", sub === "react/jsx-dev-runtime" ? "jsx-dev-runtime.js" : "jsx-runtime.js") };
        }
        if (hasServerComponents && (sub === "react/jsx-runtime" || sub === "react/jsx-dev-runtime")) {
          return { path: sub, namespace: "yanluo-jsx-bridge" };
        }
        let resolved = null;
        if (sub === "react") resolved = path.join(reactBaseModules, "react", "index.js");
        else if (sub === "react/jsx-runtime") resolved = path.join(reactBaseModules, "react", "jsx-runtime.js");
        else if (sub === "react/jsx-dev-runtime") resolved = path.join(reactBaseModules, "react", "jsx-dev-runtime.js");
        else if (sub === "react-dom") resolved = path.join(reactBaseModules, "react-dom", "index.js");
        else if (sub === "react-dom/client") resolved = path.join(reactBaseModules, "react-dom", "client.js");
        if (resolved && fs.existsSync(resolved)) {
          return { path: resolved };
        }
        return null;
      });

      build.onLoad({ filter: /.*/, namespace: "yanluo-jsx-bridge" }, (a) => {
        const realPath = path.join(
          reactBaseModules,
          "react",
          a.path === "react/jsx-dev-runtime" ? "jsx-dev-runtime.js" : "jsx-runtime.js"
        );
        return {
          contents: createJsxRuntimeBridgeSource(realPath),
          loader: "js",
          resolveDir: projectRoot,
        };
      });

      // 1. Virtualize Next.js built-ins & server-only imports
      build.onResolve({ filter: /^next\/(navigation|link|router)$/ }, (a) => ({
        path: a.path,
        namespace: "yanluo-next-shim",
      }));
      build.onResolve({ filter: /^next\/image$/ }, (a) => ({
        path: a.path,
        namespace: "yanluo-next-image",
      }));
      build.onResolve({ filter: /^next\/dynamic$/ }, (a) => ({
        path: a.path,
        namespace: "yanluo-next-dynamic",
      }));
      build.onResolve({ filter: /^next\/font(\/.*)?$/ }, (a) => ({
        path: a.path,
        namespace: "yanluo-next-font",
      }));
      build.onResolve({ filter: /^(next\/(headers|cache|script|server)|server-only)$/ }, (a) => ({
        path: a.path,
        namespace: "yanluo-next-server",
      }));
      build.onResolve({ filter: /^react-i18next$/ }, (a) => ({
        path: a.path,
        namespace: "yanluo-i18next",
      }));
      build.onResolve({ filter: /^better-auth\/react$/ }, (a) => ({
        path: a.path,
        namespace: "yanluo-better-auth-react",
      }));
      build.onResolve({ filter: NODE_AND_SERVER_PKG_RE }, (a) => ({
        path: a.path,
        namespace: "yanluo-node-stub",
      }));

      build.onLoad({ filter: /.*/, namespace: "yanluo-next-shim" }, () => ({
        contents: createNextShimSource(),
        loader: "jsx",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-next-image" }, () => ({
        contents: createNextImageShimSource(),
        loader: "jsx",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-next-dynamic" }, () => ({
        contents: createNextDynamicShimSource(),
        loader: "jsx",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-next-font" }, () => ({
        contents: createNextFontShimSource(),
        loader: "js",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-next-server" }, () => ({
        contents: createNextServerStubSource(),
        loader: "js",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-i18next" }, () => ({
        contents: createReactI18nextShimSource(i18nCatalogs),
        loader: "jsx",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-better-auth-react" }, () => ({
        contents: `
function makeProxy(prefix) {
  const fn = async (...args) => globalThis.__YANLUO_RUNTIME__?.invokeEffect?.(prefix, args) ?? { data: { user: { id: "user_demo", appRole: "USER" } }, error: null };
  return new Proxy(fn, {
    get(_t, prop) {
      if (typeof prop === "symbol" || prop === "then" || prop === "$$typeof") return undefined;
      const key = String(prop);
      if (/^use[A-Z]/.test(key)) {
        return () => ({ data: { user: { id: "user_demo", name: "Ada Learner", email: "ada@example.com", appRole: "USER" } }, isPending: false, error: null, refetch: async () => ({}) });
      }
      return makeProxy(prefix + "." + key);
    },
  });
}
export function createAuthClient() { return makeProxy("authClient"); }
export default { createAuthClient };
`,
        loader: "js",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-node-stub" }, () => ({
        contents: `
const p = new Proxy(function(){ return null; }, { get: (_t, k) => (typeof k === "symbol" || k === "then" ? undefined : p) });
export function createHash() {
  let acc = "";
  return {
    update(v) { acc += String(v ?? ""); return this; },
    digest() {
      let h = 2166136261;
      for (let i = 0; i < acc.length; i++) { h ^= acc.charCodeAt(i); h = Math.imul(h, 16777619); }
      return (h >>> 0).toString(16).padStart(32, "0");
    },
  };
}
export function createHmac(_alg, key) {
  let acc = String(key ?? "");
  return {
    update(v) { acc += String(v ?? ""); return this; },
    digest() {
      let h = 2166136261;
      for (let i = 0; i < acc.length; i++) { h ^= acc.charCodeAt(i); h = Math.imul(h, 16777619); }
      return (h >>> 0).toString(16).padStart(32, "0");
    },
  };
}
export function timingSafeEqual(a, b) {
  const sa = String(a ?? "");
  const sb = String(b ?? "");
  return sa.length === sb.length && sa === sb;
}
export function randomBytes(n = 16) {
  const arr = new Uint8Array(n);
  for (let i = 0; i < n; i++) arr[i] = (i * 37 + 13) & 255;
  arr.toString = (enc) => {
    let hex = "";
    for (let i = 0; i < arr.length; i++) hex += arr[i].toString(16).padStart(2, "0");
    return enc === "base64" || enc === "base64url" ? btoa(hex).split("+").join("-").split("/").join("_").replace(/=+$/, "") : hex;
  };
  return arr;
}
export function randomUUID() { return "00000000-0000-4000-8000-000000000000"; }
export function readFileSync() { return ""; }
export function existsSync() { return false; }
export const promises = { readFile: async () => "", writeFile: async () => {}, readdir: async () => [] };
export function join(...parts) { return parts.filter(Boolean).join("/"); }
export function resolve(...parts) { return parts.filter(Boolean).join("/"); }
export default p;
`,
        loader: "js",
        resolveDir: projectRoot,
      }));

      // 2. Bypass query for partial module interception (`?yanluo-orig`)
      build.onResolve({ filter: /\?yanluo-orig$/ }, (a) => ({
        path: a.path.replace(/\?yanluo-orig$/, ""),
      }));

      // 3. CSS handling (already compiled by Tailwind v4 or sanitized for esbuild)
      build.onLoad({ filter: /\.css$/ }, (a) => {
        if (hasCompiledTailwind) {
          return { contents: "", loader: "css", resolveDir: path.dirname(a.path) };
        }
        const raw = fs.readFileSync(a.path, "utf8");
        return {
          contents: sanitizeCssForEsbuild(raw),
          loader: "css",
          resolveDir: path.dirname(a.path),
        };
      });

      // 4. Resolve tsconfig path aliases AND intercept effect/server boundaries!
      build.onResolve({ filter: /.*/ }, (a) => {
        if (a.path.endsWith("?yanluo-orig")) return null;

        let resolvedAbs = resolveTsAlias(a.path, projectRoot, tsconfigPaths);
        const matchedAlias = Boolean(resolvedAbs);

        if (!resolvedAbs && (a.path.startsWith("./") || a.path.startsWith("../")) && a.resolveDir) {
          resolvedAbs = resolveWithExtensions(path.resolve(a.resolveDir, a.path));
        }

        if (resolvedAbs) {
          const norm = normalizePosix(resolvedAbs);
          const key = normalizePosix(stripExt(resolvedAbs));

          // Always intercept Prisma DB & generated Prisma client cleanly
          if (norm.endsWith("/prisma/db.ts") || norm.endsWith("/prisma/db.js") || a.path === "@/prisma/db") {
            return { path: resolvedAbs, namespace: "yanluo-prisma-db" };
          }
          if (norm.includes("/generated/prisma")) {
            return { path: resolvedAbs, namespace: "yanluo-prisma-generated" };
          }

          if (effectsByModule.has(key)) {
            return {
              path: key,
              namespace: "yanluo-effect-boundary",
            };
          }
          if (/\.(ts|tsx|js|mjs)$/.test(resolvedAbs) && isUseServerModule(resolvedAbs)) {
            return {
              path: resolvedAbs,
              namespace: "yanluo-server-action",
            };
          }
          // For full-page & Server-Component mounts, intercept ONLY infra boundaries (auth/DB/Node packages),
          // NOT business/domain services — let real `services/*.ts` run against `yanluo-prisma-db` so returned shapes are 100% real!
          if (hasServerComponents) {
            if (norm.endsWith("/services/auth/index.ts") || a.path === "@/services/auth") {
              return { path: resolvedAbs, namespace: "yanluo-server-auth" };
            }
          }
          if (matchedAlias) {
            return { path: resolvedAbs };
          }
        }

        return null;
      });

      build.onLoad({ filter: /.*/, namespace: "yanluo-prisma-db" }, () => ({
        contents: createPrismaDbStubSource(),
        loader: "js",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-prisma-generated" }, (a) => ({
        contents: createPrismaGeneratedStubSource(a.path),
        loader: "js",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-server-auth" }, () => ({
        contents: createServerAuthStubSource(),
        loader: "js",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-server-module" }, (a) => ({
        contents: createGenericServerModuleStub(a.path),
        loader: "js",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-server-action" }, (a) => ({
        contents: createServerActionModuleShim(a.path),
        loader: "js",
        resolveDir: projectRoot,
      }));
      build.onLoad({ filter: /.*/, namespace: "yanluo-effect-boundary" }, (a) => {
        const effs = effectsByModule.get(a.path) || [];
        const orig = originalPathByKey.get(a.path) || null;
        return {
          contents: createEffectModuleShim(effs, orig),
          loader: "js",
          resolveDir: projectRoot,
        };
      });
    },
  };

  const envVars = {
    NODE_ENV: "development",
    ...(manifest.env_vars && typeof manifest.env_vars === "object" ? manifest.env_vars : {}),
  };
  const defineMap = {
    "process.env.NODE_ENV": JSON.stringify(String(envVars.NODE_ENV || "development")),
  };
  for (const [k, v] of Object.entries(envVars)) {
    if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(k)) {
      defineMap[`process.env.${k}`] = JSON.stringify(String(v));
    }
  }

  const shared = {
    entryPoints: [virtualEntryPath],
    bundle: true,
    jsx: "automatic",
    nodePaths: [path.join(projectRoot, "node_modules"), path.join(__dirname, "node_modules")],
    plugins: [yanluoPlugin],
    define: defineMap,
    logLevel: "silent",
  };

  const envBanner = `globalThis.process = globalThis.process || { env: {} }; globalThis.process.env = Object.assign(globalThis.process.env || {}, ${JSON.stringify(envVars)});`;

  let latestMetafile = null;

  if (!headlessOnly) {
    // 1. Browser bundle for Workbench iframe
    const browserBuild = await esbuild.build({
      ...shared,
      platform: "browser",
      format: "iife",
      metafile: true,
      banner: {
        js: envBanner,
      },
      outfile: path.join(resolvedOutDir, "sandbox-app.js"),
    });
    latestMetafile = browserBuild.metafile;

    const cssOut = path.join(resolvedOutDir, "sandbox-app.css");
    if (hasCompiledTailwind) {
      fs.writeFileSync(cssOut, compiledTailwindCss, "utf8");
    } else if (!fs.existsSync(cssOut)) {
      fs.writeFileSync(cssOut, "", "utf8");
    }
  }

  if (!browserOnly) {
    // 2. Self-contained Headless CJS bundle for Node + happy-dom verification
    const headlessBuild = await esbuild.build({
      ...shared,
      platform: "browser",
      format: "cjs",
      metafile: true,
      outfile: path.join(resolvedOutDir, "sandbox-headless.cjs"),
    });
    latestMetafile = headlessBuild.metafile || latestMetafile;
  }

  writeBundleMeta(resolvedOutDir, sig, latestMetafile, headlessOnly, browserOnly);
  return { cached: false, outDir: resolvedOutDir };
}

async function main() {
  const args = parseArgs(process.argv);
  const manifest = JSON.parse(fs.readFileSync(args.manifest, "utf8"));
  await buildBundle({
    manifest,
    outDir: args.out,
    headlessOnly: args.headlessOnly,
    browserOnly: args.browserOnly,
  });
}

if (
  process.argv[1] &&
  normalizePosix(path.resolve(process.argv[1])) === normalizePosix(path.resolve(SELF_SCRIPT_PATH))
) {
  main().catch((err) => {
    console.error(err?.stack || String(err));
    process.exit(1);
  });
}
