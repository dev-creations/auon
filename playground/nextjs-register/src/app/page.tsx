"use client";

import React, { useEffect } from "react";
import { useRouter } from "next/navigation";
import Link from "next/link";

export default function HomePage() {
  const router = useRouter();

  useEffect(() => {
    router.replace("/register");
  }, [router]);

  return (
    <main className="reg-shell">
      <section className="reg-card">
        <p className="reg-subtitle">Redirecting to registration…</p>
        <Link href="/register" className="reg-link">
          Go to /register now
        </Link>
      </section>
    </main>
  );
}
