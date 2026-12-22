export const customCookiePlugin = {
  id: "custom-cookie",
  name: "Custom Cookie / Header",
  description: "Generic auth plugin for any backend (NextAuth, Lucia, Django, Rails, Go) via Cookie header",
  credentialMode: "token",

  async login({ authConfig, credentials }) {
    const value = String(credentials?.token || credentials?.cookie || credentials?.password || "").trim();
    if (!value) {
      return { ok: false, error: "Cookie or header value missing (e.g. `session_id=...`)." };
    }
    const headerName = String(authConfig?.header_name || "").trim() || "Cookie";
    const isCookieHeader = headerName.toLowerCase() === "cookie";
    return {
      ok: true,
      plugin: "custom-cookie",
      cookie: isCookieHeader ? value : "",
      headers: { [headerName]: value },
      user: {
        email: credentials?.email || "cookie-session",
        name: "Custom Cookie",
        appRole: "COOKIE",
      },
    };
  },
};
