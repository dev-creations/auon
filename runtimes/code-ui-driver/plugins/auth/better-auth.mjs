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

export const betterAuthPlugin = {
  id: "better-auth",
  name: "Better Auth",
  description: "E-Mail/Passwort-Login über Better Auth (`/api/auth/sign-in/email`) mit echten Session-Cookies & `/api/auth/get-session`",
  credentialMode: "email_password",

  async login({ baseUrl, authConfig, credentials }) {
    const cleanBase = String(baseUrl || authConfig?.base_url || "http://localhost:3000").replace(/\/+$/, "");
    const signInPath = String(authConfig?.sign_in_path || "/api/auth/sign-in/email");
    const sessionPath = String(authConfig?.session_path || "/api/auth/get-session");
    const loginUrl = `${cleanBase}${signInPath.startsWith("/") ? signInPath : `/${signInPath}`}`;

    const email = String(credentials?.email || "").trim();
    const password = String(credentials?.password || "");
    if (!email || !password) {
      return { ok: false, error: "E-Mail und Passwort sind für Better Auth erforderlich." };
    }

    try {
      const res = await fetch(loginUrl, {
        method: "POST",
        headers: {
          "content-type": "application/json",
          origin: cleanBase,
        },
        body: JSON.stringify({ email, password }),
      });
      const text = await res.text();
      let json = null;
      try { json = JSON.parse(text); } catch {}
      if (!res.ok) {
        return {
          ok: false,
          status: res.status,
          error: json?.message || json?.error || `Better Auth Login fehlgeschlagen (HTTP ${res.status}): ${text.slice(0, 140)}`,
        };
      }
      const cookie = extractCookieHeader(res.headers);
      if (!cookie) {
        return { ok: false, error: "Better Auth Login-Antwort enthielt keinen Set-Cookie-Header." };
      }

      let user = {
        email,
        name: json?.user?.name || "",
        appRole: json?.user?.appRole || json?.user?.role || "",
      };
      try {
        const sessUrl = `${cleanBase}${sessionPath.startsWith("/") ? sessionPath : `/${sessionPath}`}`;
        const sessRes = await fetch(sessUrl, { headers: { cookie, origin: cleanBase } });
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
        plugin: "better-auth",
        cookie,
        headers: { cookie },
        user,
      };
    } catch (err) {
      return {
        ok: false,
        unreachable: true,
        error: `Backend auf ${cleanBase} nicht erreichbar (${err?.cause?.code || err?.message || String(err)}).`,
      };
    }
  },
};
