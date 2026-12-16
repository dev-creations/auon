export const customCookiePlugin = {
  id: "custom-cookie",
  name: "Custom Cookie / Header",
  description: "Generisches Auth-Plugin für beliebige Backends (NextAuth, Lucia, Django, Rails, Go) über Cookie-Header",
  credentialMode: "token",

  async login({ credentials }) {
    const cookie = String(credentials?.token || credentials?.cookie || credentials?.password || "").trim();
    if (!cookie) {
      return { ok: false, error: "Cookie-String fehlt (z. B. `session_id=...`)." };
    }
    return {
      ok: true,
      plugin: "custom-cookie",
      cookie,
      headers: { cookie },
      user: {
        email: credentials?.email || "cookie-session",
        name: "Custom Cookie",
        appRole: "COOKIE",
      },
    };
  },
};
