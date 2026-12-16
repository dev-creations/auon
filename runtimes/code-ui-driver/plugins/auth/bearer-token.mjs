export const bearerTokenPlugin = {
  id: "bearer-token",
  name: "Bearer Token / API-Key",
  description: "Sendet `Authorization: Bearer <token>` (oder benutzerdefinierten Header) aus `.env` oder manueller Eingabe",
  credentialMode: "token",

  async login({ authConfig, credentials }) {
    const token = String(credentials?.token || credentials?.password || "").trim();
    if (!token) {
      return { ok: false, error: "Token fehlt (setze `token_env` in ve.config.json oder gib ein Token ein)." };
    }
    const headerName = String(authConfig?.header_name || "authorization").toLowerCase();
    const headerValue = headerName === "authorization" && !/^Bearer\s+/i.test(token) ? `Bearer ${token}` : token;
    return {
      ok: true,
      plugin: "bearer-token",
      cookie: "",
      headers: { [headerName]: headerValue },
      user: {
        email: credentials?.email || "token-account",
        name: "Bearer Token",
        appRole: "TOKEN",
      },
    };
  },
};
