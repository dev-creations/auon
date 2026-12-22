# Yanluo — Architecture

`yanluo` is an **end-to-end verification engine** (core written in **Rust**, with modular runtime and browser plugins) that unifies specifications, UI structure, pure business logic, HTTP APIs, real browser E2E user stories (including co-located `@story` & `@cleanup`), and live runtime traces over a **single canonical intermediate representation (`SpecIR`)** and a **unified JSON-RPC 2.0 driver protocol (`yanluo-driver-v1`)**.

---

## 1. Core Principle: 4 Orthogonal Layers

Instead of maintaining documentation, unit tests, E2E tests, implementation, and runtime telemetry as five disconnected truths, `yanluo` operates across 4 orthogonal layers:

1. **Behavioral Contracts in Code (JSDoc + Real TypeScript Types + Optional Overlays):**
   - Contracts live directly above real functions, Server Actions, API routes, types, and UI components (even on empty stubs *before* implementation) — or non-invasively in an external overlay file (`--overlay`) for untouched third-party codebases.
   - **Contract Snapshots (`yanluo.snapshot.json`)** serialize only normalized semantics (without line numbers or file paths) and catch silent specification weakening as `SNAPSHOT_DRIFT`.
2. **Modular Runtime & UI/API Projection (`yanluo-analyzer`):**
   - Pluggable runtime adapters auto-detect and extract routes, APIs, and framework conventions for **Next.js App Router** (`app/` and `src/app/`, route groups `(auth)`, dynamic parameters `[lang]`, `app/api/**/route.ts`), **Python (FastAPI / Django)**, **PHP (Laravel)**, and **Generic TypeScript**.
   - Native Rust AST analysis (`oxc_parser`) extracts `<form>`, `<input>`, `react-hook-form` `<FormField>`, `<Alert>`, `role="alert"`, `fetch(...)`, deep client proxy calls (`authClient.signIn.email`), `next/dynamic`, and component props.
3. **Production Implementation:**
   - Standard application code. External effects are deterministically intercepted by the `code-ui-driver` at module, proxy, or `fetch` boundaries during isolated sandbox runs.
4. **Pluggable Engines & Drivers (`EngineRegistry` + `yanluo-driver-v1`):**
   - **Model Checker (`yanluo-model-checker`):** Pure Rust SAT/domain checker formally verifies contracts for internal consistency (`YANLUO001`–`YANLUO012`: exhaustiveness, contradictory `@always` invariants, `@param`/`@throws` conflicts, branch invariant violations, API route consistency) and statically against JSX (`YANLUO101`–`YANLUO106`).
   - **Code-UI Driver (`runtimes/code-ui-driver`):** Deterministic React/Next.js sandbox without a backend (RSC-safe component-scoped bundling, type-synthesized props, isolated temp cache, single-React resolution, Next.js shims, Tailwind v4 resilience, double-click race-condition detection, interactive Yanluo Workbench).
   - **HTTP/API Driver (`yanluo-driver-http`):** Native Rust HTTP/1.1 driver verifying `@http` contracts (status, `within` latency, body & JSON fields) against live servers → `BACKEND_DEFECT`.
   - **Browser Driver (`runtimes/browser-driver`):** Modular Playwright driver supporting **Chromium**, **Firefox**, and **WebKit (Safari)** over `yanluo-driver-v1` stdio JSON-RPC → `BROWSER_DEFECT`.
   - **Runtime Trace Driver (`yanluo-driver-runtime` + `runtimes/trace-sdk`):** Verifies correlated `flow_id` JSONL runtime traces, separates `ENVIRONMENT_DRIFT` from `RUNTIME_BUG`, and exports minimal reproduction scenarios.
   - **External Custom Drivers (`--external-driver`):** Any out-of-process driver (e.g., Unity C# bridge, mobile harness) speaking `yanluo-driver-v1` over stdio JSON-RPC (see [DRIVER_PROTOCOL.md](DRIVER_PROTOCOL.md)).

---

## 2. Data Flow

```text
  Application Codebase (Next.js / Python / Laravel / TS + JSDoc) [+ optional --overlay]
               │
               ▼  (native Rust: oxc_parser + RuntimePlugin registry + JSDoc extractor)
      ┌─────────────────┐
      │  yanluo-analyzer  │  ──► TS types, contracts, JSX UI map, props, pages & API routes
      └────────┬────────┘
               ▼
      ┌─────────────────┐
      │     yanluo-ir     │  ──► canonical SpecIR + Contract Snapshot (yanluo.snapshot.json)
      └────────┬────────┘
               │
       ┌───────┼───────────────┬───────────────────────┬──────────────────────┐
       ▼       ▼               ▼                       ▼                      ▼
┌────────────┐ ┌─────────────┐ ┌──────────────┐ ┌──────────────┐ ┌───────────────────┐
│ yanluo-model-│ │ Code-UI     │ │ yanluo-driver- │ │ Browser /    │ │yanluo-driver-runtime│
│ checker    │ │ Driver +    │ │ http         │ │ External RPC │ │ (JSONL + flow_id) │
│ (SAT/OXC)  │ │ Workbench   │ │ (Rust HTTP)  │ │ (Chromium /  │ │ Drift vs. Bug +   │
│            │ │             │ │              │ │  Firefox /   │ │ Repro Export      │
│            │ │             │ │              │ │  WebKit / …) │ │                   │
└─────┬──────┘ └──────┬──────┘ └──────┬───────┘ └──────┬───────┘ └─────────┬─────────┘
      └───────────────┴───────────────┴────────────────┴───────────────────┘
                                      ▼
                       ┌──────────────────────────────────────┐
                       │ yanluo-engine Blame Pipeline           │
                       │ + EngineRegistry + SQLite History    │
                       │ + AI Logs (.yanluo/logs/) + DocGen/CLI │
                       └──────────────────────────────────────┘
```

---

## 3. Contract Syntax (Quick Reference)

### Functions, Effects & Client Proxies
```ts
/**
 * Registers a new user account.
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
For `fetch` or client-proxy boundaries, annotate `@effect POST /api/newsletter` or `@effect authClient.signIn.email`.

### UI Components (Including Multi-Step Sequences)
```tsx
/**
 * @ui.action submit -> authClient.signIn.email
 *   ok:                                          route "/[lang]/dashboard"
 *   error (with authClient.signUp.email=ok):     route "/[lang]/dashboard", call authClient.signUp.email
 *   error (with authClient.signUp.email=error):  show error, call authClient.signUp.email
 *   invalid:                                     !authClient.signIn.email
 */
```

### HTTP Endpoints & System Invariants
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

## 4. Strict Failure Attribution (Blame Pipeline)

Every failure is attributed unambiguously to its root layer (an upstream `SPEC_DEFECT` blocks downstream drivers):

1. **`SPEC_DEFECT`** — Contradictory `@always` invariants (`YANLUO008`), unsatisfiable `@param`/`@throws` (`YANLUO009`), invariant-violating branch (`YANLUO010`), or missing union/outcome coverage (`YANLUO001`–`YANLUO007`, `YANLUO011`).
2. **`SNAPSHOT_DRIFT`** — Semantic deviation from the approved `yanluo.snapshot.json`.
3. **`UI_STATIC_DEFECT`** — Static OXC analysis detects a missing trigger, effect call, branch handling, alert slot, or router (`YANLUO101`–`YANLUO106`).
4. **`UI_RUNTIME_DEFECT`** — Deterministic Code-UI driver detects an oracle violation, stuck submitting state, or double-click race condition.
5. **`BACKEND_DEFECT`** — `yanluo-driver-http` detects an unexpected status code, latency violation, or missing JSON fields.
6. **`BROWSER_DEFECT`** — Real Playwright browser driver (Chromium/Firefox/WebKit) detects an integration, hydration, console, layout, `@story`, or routing defect.
7. **`ENVIRONMENT_DRIFT` vs. `RUNTIME_BUG`** — `yanluo-driver-runtime` separates external SLA/assumption violations from true runtime invariant bugs and exports minimal reproduction scenarios.
