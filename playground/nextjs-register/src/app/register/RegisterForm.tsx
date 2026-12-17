"use client";

import React, { useState } from "react";
import { useRouter } from "next/navigation";
import { registerUser } from "@/lib/auth";

function isValidEmail(value: string): boolean {
  return /^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(value.trim());
}

/**
 * Registration form for new users.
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
      setError("Please enter a valid email address.");
      return;
    }

    if (password.length < 8) {
      setError("Password must be at least 8 characters long.");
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
          setError(`Password too weak: ${result.reason}`);
          break;
        case "email_taken":
          setError("This email address is already registered.");
          break;
        case "network_error":
          setError("Connection to server failed. Please try again.");
          break;
      }
    } catch (err) {
      const message =
        err instanceof Error ? err.message : "Unknown error during registration.";
      setError(message);
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <section className="reg-card" aria-labelledby="register-heading">
      <div className="reg-eyebrow">ACME WORKSPACE · ACCOUNT</div>
      <h1 id="register-heading" className="reg-title">
        Create account
      </h1>
      <p className="reg-subtitle">
        Enter your email and a secure password to continue.
      </p>

      <form onSubmit={handleSubmit} className="reg-form" noValidate>
        <div className="reg-field">
          <label htmlFor="email" className="reg-label">
            Email address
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
            Password
          </label>
          <input
            id="password"
            name="password"
            type="password"
            autoComplete="new-password"
            required
            minLength={8}
            placeholder="At least 8 characters"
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
          {submitting ? "Registering…" : "Register"}
        </button>
      </form>
    </section>
  );
}
