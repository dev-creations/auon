export const customCookiePlugin = {
  id: "custom-cookie",
  name: "Custom Cookie / Header",
  description: "Generic auth plugin for any backend (NextAuth, Lucia, Django, Rails, Go) via Cookie header",
  credentialMode: "token",

  async login({ credentials }) {
    const cookie = String(credentials?.token || credentials?.cookie || credentials?.password || "").trim();
    if (!cookie) {
      return { ok: false, error: "Cookie string missing (e.g. `session_id=...`)." };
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
