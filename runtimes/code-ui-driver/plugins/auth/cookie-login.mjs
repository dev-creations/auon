function extractCookieHeader(headers) {
  let setCookies = [];
  if (typeof headers.getSetCookie === "function") {
    setCookies = headers.getSetCookie();
  } else {
    const raw = headers.get("set-cookie");
    if (raw) setCookies = [raw];
  }
  const pairs = [];
  for (const sc of setCookies) {
    const first = String(sc).split(";")[0]?.trim();
    if (first && first.includes("=")) pairs.push(first);
  }
  return pairs.join("; ");
}

function extractErrorMessage(json, status, text) {
  if (typeof json?.message === "string" && json.message.trim()) {
    return json.message;
  }
  if (json?.error !== undefined && json?.error !== null) {
    if (typeof json.error === "string" && json.error.trim()) {
      return json.error;
    }
    if (typeof json.error?.message === "string" && json.error.message.trim()) {
      return json.error.message;
    }
    if (typeof json.error === "object") {
      try {
        return JSON.stringify(json.error);
      } catch {}
    }
    return String(json.error);
  }
  if (json?.message && typeof json.message === "object") {
    try {
      return JSON.stringify(json.message);
    } catch {}
  }
  return `Session login failed (HTTP ${status}): ${String(text || "").slice(0, 140)}`;
}

export const cookieLoginPlugin = {
  id: "cookie-login",
  name: "Session Cookie Login",
  description: "Generic email/password POST login (`sign_in_path`) that captures Set-Cookie headers and verifies `session_path` (works with Go, Express, Laravel, Django, Better Auth, etc.)",
  credentialMode: "email_password",

  async login({ baseUrl, authConfig, credentials }) {
    const cleanBase = String(baseUrl || authConfig?.base_url || "http://localhost:3000").replace(/\/+$/, "");
    const signInPath = String(authConfig?.sign_in_path || "/api/auth/sign-in/email");
    const sessionPath = String(authConfig?.session_path || "/api/auth/get-session");
    const loginUrl = `${cleanBase}${signInPath.startsWith("/") ? signInPath : `/${signInPath}`}`;

    const email = String(credentials?.email || "").trim();
    const password = String(credentials?.password || "");
    if (!email || !password) {
      return { ok: false, error: "Email and password are required for session cookie login." };
    }

    try {
      const res = await fetch(loginUrl, {
        method: "POST",
        redirect: "manual",
        signal: AbortSignal.timeout(15000),
        headers: {
          "content-type": "application/json",
          origin: cleanBase,
        },
        body: JSON.stringify({ email, password }),
      });
      const text = await res.text();
      let json = null;
      try { json = JSON.parse(text); } catch {}
      const cookie = extractCookieHeader(res.headers);
      const isRedirectWithCookie = res.status >= 300 && res.status < 400 && Boolean(cookie);
      if (!res.ok && !isRedirectWithCookie) {
        return {
          ok: false,
          status: res.status,
          error: extractErrorMessage(json, res.status, text),
        };
      }
      if (!cookie) {
        return { ok: false, error: "Login response did not contain a Set-Cookie header." };
      }

      let user = {
        email,
        name: json?.user?.name || "",
        appRole: json?.user?.appRole || json?.user?.role || "",
      };
      try {
        const sessUrl = `${cleanBase}${sessionPath.startsWith("/") ? sessionPath : `/${sessionPath}`}`;
        const sessRes = await fetch(sessUrl, {
          headers: { cookie, origin: cleanBase },
          signal: AbortSignal.timeout(15000),
        });
        if (sessRes.ok) {
          const sessJson = await sessRes.json();
          if (sessJson?.user) {
            user = {
              email: sessJson.user.email || email,
              name: sessJson.user.name || "",
              appRole: sessJson.user.appRole || sessJson.user.role || "",
            };
          }
        }
      } catch {}

      return {
        ok: true,
        plugin: "cookie-login",
        cookie,
        headers: { cookie },
        user,
      };
    } catch (err) {
      return {
        ok: false,
        unreachable: true,
        error: `Backend at ${cleanBase} is unreachable (${err?.cause?.code || err?.message || String(err)}).`,
      };
    }
  },
};
