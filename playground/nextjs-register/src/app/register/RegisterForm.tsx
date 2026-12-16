"use client";

import React, { useState } from "react";
import { useRouter } from "next/navigation";
import { registerUser } from "@/lib/auth";

function isValidEmail(value: string): boolean {
  return /^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(value.trim());
}

/**
 * Registrierungsformular für neue Benutzer.
 *
 * @ui.action submit -> registerUser
 *   ok:            route "/dashboard"
 *   weak_password: show error(reason)
 *   email_taken:   show error
 *   network_error: show error
 *   invalid:       show error, !registerUser
 */
export function RegisterForm() {
  const router = useRouter();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  async function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (submitting) return;

    if (!isValidEmail(email)) {
      setError("Bitte eine gültige E-Mail-Adresse eingeben.");
      return;
    }

    if (password.length < 8) {
      setError("Das Passwort muss mindestens 8 Zeichen lang sein.");
      return;
    }

    setError(null);
    setSubmitting(true);

    try {
      const result = await registerUser(email.trim(), password);

      switch (result.kind) {
        case "ok":
          router.push(`/dashboard?user=${encodeURIComponent(result.userId)}`);
          break;
        case "weak_password":
          setError(`Passwort zu schwach: ${result.reason}`);
          break;
        case "email_taken":
          setError("Diese E-Mail-Adresse ist bereits registriert.");
          break;
        case "network_error":
          setError("Verbindung zum Server fehlgeschlagen. Bitte erneut versuchen.");
          break;
      }
    } catch (err) {
      const message =
        err instanceof Error ? err.message : "Unbekannter Fehler bei der Registrierung.";
      setError(message);
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <section className="reg-card" aria-labelledby="register-heading">
      <div className="reg-eyebrow">ACME WORKSPACE · ACCOUNT</div>
      <h1 id="register-heading" className="reg-title">
        Konto erstellen
      </h1>
      <p className="reg-subtitle">
        Gib deine E-Mail und ein sicheres Passwort ein, um fortzufahren.
      </p>

      <form onSubmit={handleSubmit} className="reg-form" noValidate>
        <div className="reg-field">
          <label htmlFor="email" className="reg-label">
            E-Mail-Adresse
          </label>
          <input
            id="email"
            name="email"
            type="email"
            autoComplete="email"
            required
            placeholder="ada@example.com"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            aria-invalid={error !== null && !isValidEmail(email)}
            className="reg-input"
          />
        </div>

        <div className="reg-field">
          <label htmlFor="password" className="reg-label">
            Passwort
          </label>
          <input
            id="password"
            name="password"
            type="password"
            autoComplete="new-password"
            required
            minLength={8}
            placeholder="Mindestens 8 Zeichen"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            aria-invalid={error !== null && password.length < 8}
            className="reg-input"
          />
        </div>

        {error && (
          <div role="alert" data-slot="error" className="reg-error">
            {error}
          </div>
        )}

        <button
          type="submit"
          disabled={submitting}
          className="reg-submit"
        >
          {submitting ? "Wird registriert…" : "Registrieren"}
        </button>
      </form>
    </section>
  );
}
