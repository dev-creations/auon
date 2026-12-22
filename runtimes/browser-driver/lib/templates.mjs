export function interpolateStoryTemplate(str, vars) {
  if (typeof str !== "string" || !str.includes("{{")) return str;
  return str.replace(/\{\{\s*([a-zA-Z0-9_.-]+)\s*\}\}/g, (full, key) => {
    if (Object.prototype.hasOwnProperty.call(vars, key) && vars[key] !== undefined && vars[key] !== null) {
      return String(vars[key]);
    }
    return full;
  });
}

export function findUnresolvedTemplates(val) {
  const found = [];
  const scan = (v) => {
    if (typeof v === "string") {
      const m = v.match(/\{\{\s*([a-zA-Z0-9_.-]+)\s*\}\}/g);
      if (m) found.push(...m);
    } else if (v && typeof v === "object") {
      for (const k of Object.keys(v)) scan(v[k]);
    }
  };
  scan(val);
  return [...new Set(found)];
}

export function interpolateStepObject(step, vars) {
  const walk = (v) => {
    if (typeof v === "string") return interpolateStoryTemplate(v, vars);
    if (Array.isArray(v)) return v.map(walk);
    if (v && typeof v === "object") {
      const out = {};
      for (const [k, val] of Object.entries(v)) out[k] = walk(val);
      return out;
    }
    return v;
  };
  return walk(step);
}

const FORBIDDEN_KEYS = new Set(["__proto__", "constructor", "prototype"]);

export function getJsonByDotPath(obj, dotPath) {
  if (obj === null || obj === undefined || !dotPath) return undefined;
  const parts = String(dotPath)
    .replace(/^response\./, "")
    .replace(/^body\./, "")
    .split(".")
    .filter(Boolean);
  let cur = obj;
  for (const p of parts) {
    if (FORBIDDEN_KEYS.has(p)) return undefined;
    if (cur === null || cur === undefined || typeof cur !== "object") return undefined;
    if (!Object.prototype.hasOwnProperty.call(cur, p)) return undefined;
    cur = cur[p];
  }
  return cur;
}

export function matchAndCaptureRoute(actualPath, pattern, materializeBrowserRoute) {
  const actualSegs = String(actualPath || "/").split("?")[0].split("/").filter(Boolean);
  const normPat = String(pattern || "/").split("?")[0];
  const patSegs = normPat.split("/").filter(Boolean);
  const parseParamSeg = (s) => {
    let m;
    if ((m = s.match(/^\[\[\.\.\.([^\]]+)\]\]$/))) return { key: m[1].trim(), catchAll: true, optional: true };
    if ((m = s.match(/^\[\.\.\.([^\]]+)\]$/))) return { key: m[1].trim(), catchAll: true, optional: false };
    if ((m = s.match(/^\[([^\]]+)\]$/))) return { key: m[1].trim(), catchAll: false, optional: false };
    if ((m = s.match(/^\{(\.\.\.)?([a-zA-Z_][a-zA-Z0-9_]*)(?::[^}?]+)?(\?)?\}$/))) {
      return { key: m[2], catchAll: Boolean(m[1]), optional: Boolean(m[3]) };
    }
    if ((m = s.match(/^<(?:([a-zA-Z_][a-zA-Z0-9_]*):)?([a-zA-Z_][a-zA-Z0-9_]*)>$/))) {
      return { key: m[2], catchAll: (m[1] || "").toLowerCase() === "path", optional: false };
    }
    if ((m = s.match(/^:([a-zA-Z_][a-zA-Z0-9_]*)(\?)?$/))) {
      return { key: m[1], catchAll: false, optional: Boolean(m[2]) };
    }
    return null;
  };
  const hasCaptures = patSegs.some((s) => Boolean(parseParamSeg(s)));
  if (!hasCaptures) {
    const normExp = materializeBrowserRoute(normPat);
    const ok = actualPath === normExp || actualPath.endsWith(normExp);
    return { ok, captured: Object.create(null) };
  }
  const captured = Object.create(null);
  let pi = 0;
  let ai = 0;
  while (pi < patSegs.length) {
    const ps = patSegs[pi];
    const param = parseParamSeg(ps);
    if (param) {
      if (param.catchAll) {
        const remaining = patSegs.length - pi - 1;
        const end = actualSegs.length - remaining;
        if (!param.optional && end <= ai) {
          return { ok: false, captured: Object.create(null) };
        }
        if (end < ai) {
          return { ok: false, captured: Object.create(null) };
        }
        if (!FORBIDDEN_KEYS.has(param.key)) {
          captured[param.key] = actualSegs
            .slice(ai, end)
            .map((seg) => {
              try { return decodeURIComponent(seg); } catch { return seg; }
            })
            .join("/");
        }
        ai = end;
        pi++;
        continue;
      }
      if (ai >= actualSegs.length) {
        if (param.optional) {
          pi++;
          continue;
        }
        return { ok: false, captured: Object.create(null) };
      }
      if (!FORBIDDEN_KEYS.has(param.key)) {
        try { captured[param.key] = decodeURIComponent(actualSegs[ai]); } catch { captured[param.key] = actualSegs[ai]; }
      }
      ai++;
      pi++;
      continue;
    }
    if (ai >= actualSegs.length || ps !== actualSegs[ai]) {
      return { ok: false, captured: Object.create(null) };
    }
    ai++;
    pi++;
  }
  if (ai !== actualSegs.length) {
    return { ok: false, captured: Object.create(null) };
  }
  return { ok: true, captured };
}
