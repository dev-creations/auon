"use client";

import React, { Suspense } from "react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";

function DashboardContent() {
  const params = useSearchParams();
  const userId = params.get("user") ?? "unknown";

  return (
    <main className="reg-shell">
      <section className="reg-card">
        <div className="reg-eyebrow">DASHBOARD · AUTHENTICATED</div>
        <h1 className="reg-title">Welcome!</h1>
        <p className="reg-subtitle">
          Registration succeeded. Active user ID:
        </p>
        <div className="reg-badge" data-slot="user-id">
          {userId}
        </div>
        <div style={{ marginTop: "20px" }}>
          <Link href="/register" className="reg-link">
            ← Back to registration
          </Link>
        </div>
      </section>
    </main>
  );
}

export default function DashboardPage() {
  return (
    <Suspense fallback={null}>
      <DashboardContent />
    </Suspense>
  );
}
