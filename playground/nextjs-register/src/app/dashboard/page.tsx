"use client";

import React from "react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";

export default function DashboardPage() {
  const params = useSearchParams();
  const userId = params.get("user") ?? "unbekannt";

  return (
    <main className="reg-shell">
      <section className="reg-card">
        <div className="reg-eyebrow">DASHBOARD · AUTHENTICATED</div>
        <h1 className="reg-title">Willkommen!</h1>
        <p className="reg-subtitle">
          Die Registrierung war erfolgreich. Aktive Benutzer-ID:
        </p>
        <div className="reg-badge" data-slot="user-id">
          {userId}
        </div>
        <div style={{ marginTop: "20px" }}>
          <Link href="/register" className="reg-link">
            ← Zurück zur Registrierung
          </Link>
        </div>
      </section>
    </main>
  );
}
