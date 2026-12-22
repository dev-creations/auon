export const bearerTokenPlugin = {
  id: "bearer-token",
  name: "Bearer Token / API-Key",
  description: "Sends `Authorization: Bearer <token>` (or a custom header) from `.env` or manual input",
  credentialMode: "token",

  async login({ authConfig, credentials }) {
    const token = String(credentials?.token || credentials?.password || "").trim();
    if (!token) {
      return { ok: false, error: "Token missing (set `token_env` in yanluo.config.json or enter a token)." };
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
