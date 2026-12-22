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

const ALIASES = new Map([
  ["better-auth", cookieLoginPlugin.id],
]);

export function getAuthPlugin(pluginId) {
  const raw = String(pluginId || "cookie-login").trim();
  const canonical = ALIASES.get(raw) || raw;
  return REGISTRY.get(canonical) || null;
}

export function listAuthPlugins() {
  return Array.from(REGISTRY.values()).map((p) => ({
    id: p.id,
    name: p.name,
    description: p.description,
    credentialMode: p.credentialMode,
  }));
}

export function readProjectEnv(projectRoot) {
  const out = {};
  for (const name of [".env", ".env.local"]) {
    const p = path.join(projectRoot, name);
    if (!fs.existsSync(p)) continue;
    try {
      for (const rawLine of fs.readFileSync(p, "utf8").split(/\r?\n/)) {
        const line = rawLine.trim();
        if (!line || line.startsWith("#")) continue;
        const eq = line.indexOf("=");
        if (eq <= 0) continue;
        const key = line.slice(0, eq).trim();
        let val = line.slice(eq + 1).trim();
        if ((val.startsWith('"') && val.endsWith('"')) || (val.startsWith("'") && val.endsWith("'"))) {
          val = val.slice(1, -1);
        }
        out[key] = val;
      }
    } catch {}
  }
  return { ...out, ...process.env };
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
