# Auon (`auon`) — Architektur

`auon` ist eine **End-to-End-Verifikations-Engine** (Kern in **Rust**, primäres UI-Target **Next.js / React**), die Spezifikation, UI-Struktur, Business-Logik, HTTP-APIs, echte Browser-E2E-Tests (inkl. co-located `@story` & `@cleanup`) und Live-Laufzeit-Traces über **eine einzige kanonische Zwischenrepräsentation (`SpecIR`)** und ein **einheitliches JSON-RPC-2.0-Driver-Protokoll (`ve-driver-v1`)** zusammenführt.

---

## 1. Grundprinzip: 4 Ebenen statt 5 getrennter Sichten

Statt Dokumentation, Unit-Tests, E2E-Tests, Code und Laufzeit als fünf unverbundene Wahrheiten zu pflegen, arbeitet `auon` mit 4 orthogonalen Ebenen:

1. **Verhaltens-Contracts im Code (JSDoc + echte TS-Typen + optionale nicht-invasive Overlays):**
   - Verträge stehen direkt über den echten Funktionen, Server Actions, API-Routen, Typen und UI-Komponenten (auch an leeren Stubs *vor* der Implementierung) — oder nicht-invasiv in einer externen Overlay-Datei (`--overlay`) für unveränderte Drittprojekte.
   - **Contract Snapshots (`auon.snapshot.json`)** serialisieren nur die normalisierte Semantik ohne Zeilennummern/Pfade und stoppen stilles Aufweichen als `SNAPSHOT_DRIFT`.
2. **UI- & API-Projektion (HTML/JSX & Next.js App Router → Rust `oxc`):**
   - Extrahiert App-Router-Pages unter `app/` **und** `src/app/` (inkl. Route-Groups `(auth)` und dynamischer Parameter `[lang]`), `app/api/**/route.ts`-Handler (Methoden, Statuscodes, Fehlercodes), `<form>`, `<input>`, `react-hook-form` `<FormField>`, `<Alert>`, `role="alert"`, `fetch(...)`, tiefe Client-Proxy-Aufrufe (`authClient.signIn.email`), `next/dynamic` und Komponenten-Props.
3. **Implementierung (Next.js / TypeScript / beliebige Backends):**
   - Normaler Produktionscode. Externe Effekte werden vom `Code-UI-Driver` an Modul-, Proxy- oder `fetch`-Grenzen deterministisch abgefangen.
4. **Austauschbare Driver (`ve-driver-v1`):**
   - **Model-Driver (`auon-model-checker`):** Reiner Rust-SAT-/Domain-Checker prüft Contracts formal in sich selbst (`VE001`–`VE012`: Exhaustiveness, widersprüchliche `@always`-Invarianten, `@param`/`@throws`-Widersprüche, Branch-Invarianten-Verletzungen, API-Route-Konsistenz) sowie statisch gegen JSX (`VE101`–`VE106`).
   - **Code-UI-Driver (`runtimes/code-ui-driver`):** Deterministische Next.js-Webanwendung ohne Backend (RSC-sicheres komponenten-skaliertes Bundling, typ-synthetisierte Props, isolierter Temp-Cache, Single-React-Auflösung, Next.js-Shims, Tailwind-v4-Resilienz, P6-Race-Condition-Check, interaktive Auon Workbench).
   - **HTTP/API-Driver (`auon-driver-http`):** Nativer Rust HTTP/1.1-„curl“-Driver prüft `@http`-Contracts (Status, `within`-Latenz, Body & JSON-Felder) gegen reale Server → `BACKEND_DEFECT`.
   - **Browser-Driver (`runtimes/browser-driver`):** Echter Headless-Chromium/Playwright-Driver über `ve-driver-v1` Stdio-JSON-RPC → `BROWSER_DEFECT`.
   - **Runtime-Trace-Driver (`auon-driver-runtime` + `runtimes/trace-sdk`):** Verifiziert korrelierte `flow_id`-JSONL-Laufzeit-Traces, trennt `ENVIRONMENT_DRIFT` von `RUNTIME_BUG` und exportiert minimale Repro-Szenarien.
   - **Externe Custom Driver (`--external-driver`):** Beliebige Out-of-Process-Driver (z. B. Unity C#-Bridge) über `ve-driver-v1` Stdio-JSON-RPC (siehe [DRIVER_PROTOCOL.md](DRIVER_PROTOCOL.md)).

---

## 2. Datenfluss

```text
  Next.js Projekt (TS/TSX + JSDoc) [+ optional --overlay]
               │
               ▼  (nativ Rust: oxc_parser + JSDoc/App-Router/API-Extraktor)
      ┌─────────────────┐
      │  auon-analyzer  │  ──► TS-Typen, Contracts, JSX-UI-Map, Props, API-Routen
      └────────┬────────┘
               ▼
      ┌─────────────────┐
      │     auon-ir     │  ──► kanonische SpecIR + Contract-Snapshot (auon.snapshot.json)
      └────────┬────────┘
               │
       ┌───────┼───────────────┬───────────────────────┬──────────────────────┐
       ▼       ▼               ▼                       ▼                      ▼
┌────────────┐ ┌─────────────┐ ┌──────────────┐ ┌──────────────┐ ┌───────────────────┐
│ auon-model-│ │ Code-UI-    │ │ auon-driver- │ │ Browser /    │ │auon-driver-runtime│
│ checker    │ │ Driver +    │ │ http         │ │ External RPC │ │ (JSONL + flow_id) │
│ (SAT/OXC)  │ │ Workbench   │ │ (Rust HTTP)  │ │ (Playwright/ │ │ Drift vs. Bug +   │
│            │ │             │ │              │ │  Unity SDK)  │ │ Repro-Export      │
└─────┬──────┘ └──────┬──────┘ └──────┬───────┘ └──────┬───────┘ └─────────┬─────────┘
      └───────────────┴───────────────┴────────────────┴───────────────────┘
                                      ▼
                       ┌─────────────────────────────┐
                       │ auon-engine Blame-Pipeline  │
                       │ + DocGen + CLI (`auon`)     │
                       └─────────────────────────────┘
```

---

## 3. Contract-Syntax (Kurzreferenz)

### Funktionen, Effekte & Client-Proxies
```ts
/**
 * Registriert einen neuen Benutzer.
 *
 * @param email    valid email
 * @param password length >= 8
 * @throws !valid(email)
 * @throws password.length < 8
 * @returns.async within 2s
 *   ok:            { userId }
 *   weak_password: { reason }
 *   email_taken
 *   network_error
 */
export async function registerUser(email: string, password: string): Promise<RegisterResult> { ... }
```
Für `fetch`- oder Client-Proxy-Grenzen zusätzlich `@effect POST /api/newsletter` oder `@effect authClient.signIn.email`.

### UI-Komponenten (inkl. Multi-Step-Sequenzen)
```tsx
/**
 * @ui.action submit -> authClient.signIn.email
 *   ok:                                          route "/[lang]/dashboard"
 *   error (with authClient.signUp.email=ok):     route "/[lang]/dashboard", call authClient.signUp.email
 *   error (with authClient.signUp.email=error):  show error, call authClient.signUp.email
 *   invalid:                                     !authClient.signIn.email
 */
```

### HTTP-Endpoints & System-Invarianten
```ts
/**
 * @http POST /api/newsletter within 2s
 *   invalid_email: status 400, form { email: "", locale: "en" }, contains "invalid_email"
 */

/**
 * @state Session
 * @always route == "/dashboard" => user != null
 * @eventually submitting => within 5s !submitting
 */
```

---

## 4. Strikte Fehler-Attribution (Blame-Pipeline)

Jeder Fehler wird eindeutig seiner Ursache zugeordnet (ein vorgelagerter `SPEC_DEFECT` blockiert nachgelagerte Driver):

1. **`SPEC_DEFECT`** — Widersprüchliche `@always`-Invarianten (`VE008`), unerfüllbare `@param`/`@throws` (`VE009`), Invarianten-brechender Branch (`VE010`), fehlende Union-/Outcome-Abdeckung (`VE001`–`VE007`, `VE011`).
2. **`SNAPSHOT_DRIFT`** — Semantische Abweichung vom freigegebenen `auon.snapshot.json`.
3. **`UI_STATIC_DEFECT`** — Statische OXC-Analyse meldet fehlenden Trigger, Effekt-Aufruf, Branch-Behandlung, Alert-Slot oder Router (`VE101`–`VE106`).
4. **`UI_RUNTIME_DEFECT`** — Deterministischer Code-UI-Driver meldet Orakel-Verletzung, hängenden Submit-Zustand oder Doppelklick-Race-Condition.
5. **`BACKEND_DEFECT`** — `auon-driver-http` meldet fehlerhaften Status, Latenz-Überschreitung oder fehlende JSON-Felder.
6. **`BROWSER_DEFECT`** — Echter Playwright/Chromium Browser-Driver meldet Integrations-/Hydration-/Routing-Defekt.
7. **`ENVIRONMENT_DRIFT` vs. `RUNTIME_BUG`** — `auon-driver-runtime` trennt externe SLA-/Annahmen-Brüche von echten Laufzeit-Invarianten-Fehlern und exportiert minimale Repro-Szenarien.
