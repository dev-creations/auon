import fs from "node:fs";
import path from "node:path";
import { cookieLoginPlugin } from "./cookie-login.mjs";
import { bearerTokenPlugin } from "./bearer-token.mjs";
import { customCookiePlugin } from "./custom-cookie.mjs";

const REGISTRY = new Map([
  [cookieLoginPlugin.id, cookieLoginPlugin],
  [bearerTokenPlugin.id, bearerTokenPlugin],
  [customCookiePlugin.id, customCookiePlugin],
]);

export function getAuthPlugin(pluginId) {
  return REGISTRY.get(String(pluginId || "cookie-login").trim()) || null;
}

export function listAuthPlugins() {
  return Array.from(REGISTRY.values()).map((p) => ({
    id: p.id,
    name: p.name,
    description: p.description,
    credentialMode: p.credentialMode,
  }));
}

export function parseEnvValue(rawVal) {
  const trimmed = String(rawVal ?? "").trim();
  if (!trimmed) return "";

  if (trimmed.startsWith('"')) {
    let out = "";
    for (let i = 1; i < trimmed.length; i++) {
      const ch = trimmed[i];
      if (ch === "\\" && i + 1 < trimmed.length) {
        const next = trimmed[++i];
        if (next === "n") out += "\n";
        else if (next === "r") out += "\r";
        else if (next === "t") out += "\t";
        else if (next === '"' || next === "\\") out += next;
        else out += "\\" + next;
        continue;
      }
      if (ch === '"') {
        return out;
      }
      out += ch;
    }
    return trimmed;
  }

  if (trimmed.startsWith("'")) {
    const endIdx = trimmed.indexOf("'", 1);
    if (endIdx !== -1) {
      return trimmed.slice(1, endIdx);
    }
    return trimmed;
  }

  const hashIdx = trimmed.indexOf("#");
  const withoutComment = hashIdx >= 0 ? trimmed.slice(0, hashIdx) : trimmed;
  return withoutComment.trim();
}

export function parseEnvContent(content) {
  const out = {};
  for (const rawLine of String(content || "").split(/\r?\n/)) {
    let line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;
    line = line.replace(/^export\s+/, "");
    const eq = line.indexOf("=");
    if (eq <= 0) continue;
    const key = line.slice(0, eq).trim();
    if (!key) continue;
    out[key] = parseEnvValue(line.slice(eq + 1));
  }
  return out;
}

export function mergeEnvWithProcess(fileEnv, procEnv = process.env) {
  const merged = { ...fileEnv };
  for (const [k, v] of Object.entries(procEnv || {})) {
    if (v === undefined) continue;
    if (v === "" && merged[k] !== undefined && merged[k] !== "") continue;
    merged[k] = v;
  }
  return merged;
}

export function readProjectEnv(projectRoot) {
  const out = {};
  for (const name of [".env", ".env.local"]) {
    const p = path.join(projectRoot, name);
    if (!fs.existsSync(p)) continue;
    try {
      Object.assign(out, parseEnvContent(fs.readFileSync(p, "utf8")));
    } catch {}
  }
  return mergeEnvWithProcess(out, process.env);
}

/**
 * Resolves credentials strictly from the account's declared `.env` keys in `yanluo.config.json`.
 * Never hardcodes project-specific env variable names in the engine!
 */
export function resolveAccountEnvCredentials(projectRoot, account) {
  if (!account || account.auth === "none") {
    return { configured: true, mode: "none", credentials: null, missingEnvs: [] };
  }
  const env = readProjectEnv(projectRoot);
  if (account.auth === "token_env") {
    const tk = String(account.token_env || "").trim();
    if (!tk) return { configured: false, mode: "token_env", credentials: null, missingEnvs: ["<token_env>"] };
    const val = env[tk] || "";
    return val
      ? { configured: true, mode: "token_env", credentials: { token: val }, missingEnvs: [] }
      : { configured: false, mode: "token_env", credentials: null, missingEnvs: [tk] };
  }
  // Default: "env" (email_env + password_env)
  const ek = String(account.email_env || "").trim();
  const pk = String(account.password_env || "").trim();
  const missing = [];
  if (!ek || !env[ek]) missing.push(ek || "<email_env>");
  if (!pk || !env[pk]) missing.push(pk || "<password_env>");
  if (missing.length > 0) {
    return { configured: false, mode: "env", credentials: null, missingEnvs: missing };
  }
  return {
    configured: true,
    mode: "env",
    credentials: { email: env[ek], password: env[pk] },
    missingEnvs: [],
  };
}
