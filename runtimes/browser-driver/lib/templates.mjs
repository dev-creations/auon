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

export function getJsonByDotPath(obj, dotPath) {
  if (obj === null || obj === undefined || !dotPath) return undefined;
  const parts = String(dotPath)
    .replace(/^response\./, "")
    .replace(/^body\./, "")
    .split(".")
    .filter(Boolean);
  let cur = obj;
  for (const p of parts) {
    if (cur === null || cur === undefined) return undefined;
    cur = cur[p];
  }
  return cur;
}

export function matchAndCaptureRoute(actualPath, pattern, materializeBrowserRoute) {
  const actualSegs = String(actualPath || "/").split("?")[0].split("/").filter(Boolean);
  const normPat = String(pattern || "/").split("?")[0];
  const patSegs = normPat.split("/").filter(Boolean);
  const hasCaptures = patSegs.some(
    (s) => /^:[a-zA-Z_][a-zA-Z0-9_]*$/.test(s) || /^\{[a-zA-Z_][a-zA-Z0-9_]*\}$/.test(s)
  );
  if (!hasCaptures) {
    const normExp = materializeBrowserRoute(normPat);
    const ok = actualPath === normExp || actualPath.endsWith(normExp);
    return { ok, captured: {} };
  }
  if (actualSegs.length !== patSegs.length) {
    return { ok: false, captured: {} };
  }
  const captured = {};
  for (let i = 0; i < patSegs.length; i++) {
    const ps = patSegs[i];
    const as = actualSegs[i];
    if (/^:[a-zA-Z_][a-zA-Z0-9_]*$/.test(ps)) {
      captured[ps.slice(1)] = decodeURIComponent(as);
    } else if (/^\{[a-zA-Z_][a-zA-Z0-9_]*\}$/.test(ps)) {
      captured[ps.slice(1, -1)] = decodeURIComponent(as);
    } else if (ps.startsWith("[") && ps.endsWith("]")) {
      captured[ps.slice(1, -1)] = decodeURIComponent(as);
    } else if (ps !== as) {
      return { ok: false, captured: {} };
    }
  }
  return { ok: true, captured };
}
