export type RegisterResult =
  | { kind: "ok"; userId: string }
  | { kind: "weak_password"; reason: string }
  | { kind: "email_taken" }
  | { kind: "network_error" };

/**
 * Registriert einen neuen Benutzer über die Auth-API.
 *
 * @param email    valid email
 * @param password length >= 8
 *
 * @throws !valid(email)
 * @throws password.length < 8
 *
 * @returns.async within 2s
 *   ok:            { userId }
 *   weak_password: { reason }
 *   email_taken
 *   network_error
 */
export async function registerUser(
  email: string,
  password: string
): Promise<RegisterResult> {
  if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) {
    throw new Error("Ungültige E-Mail-Adresse");
  }
  if (password.length < 8) {
    throw new Error("Passwort muss mindestens 8 Zeichen lang sein");
  }

  try {
    const response = await fetch("/api/register", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email, password }),
    });

    if (response.status === 200) {
      const data = (await response.json()) as { userId: string };
      return { kind: "ok", userId: data.userId };
    }
    if (response.status === 422) {
      const data = (await response.json()) as { reason?: string };
      return {
        kind: "weak_password",
        reason: data.reason ?? "Passwort erfüllt nicht die Sicherheitsregeln",
      };
    }
    if (response.status === 409) {
      return { kind: "email_taken" };
    }
    return { kind: "network_error" };
  } catch {
    return { kind: "network_error" };
  }
}
