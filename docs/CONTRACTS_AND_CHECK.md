# Contracts, Formal Model Checking, Snapshots, Living Docs & Traces

Beyond live HTTP API tests and Playwright Browser E2E journeys, Yanluo provides instant static & formal verification layers that catch bugs in milliseconds — before a server or browser ever starts.

---

## 1. System State Invariants & SAT Model Checking (`@state`, `@always`, `@eventually`, `@assumes`)

Declare system invariants in any supported language using native comments:

```rust
/// @state AuthSession
/// @always route == "/dashboard" => user != null
/// @always submitting == true => last_error == null
/// @eventually submitting => within 5s !submitting
/// @assumes auth.latency_ms < 2000
pub struct AuthSession { ... }
```

When you run `yanluo check`, Yanluo's pure Rust finite-domain SAT solver (`yanluo-model-checker`) proves:
- **`YANLUO008` (Contradiction SAT):** Are all `@always` invariants simultaneously satisfiable? If two rules contradict each other (e.g., `status == "done" => title != ""` and `status == "done" => title == ""`), `yanluo check` blocks immediately with `SPEC_DEFECT`.
- **`YANLUO010` (Post-State Preservation):** Does any `@ui.action` branch produce a post-state (route + error/user slot) that violates an `@always` invariant?
- **`YANLUO009` (Precondition / `@throws` Boundary Consistency):** Do `@param` preconditions contradict `@throws` guards (e.g., overlapping `>= 8` vs `<= 8`)?

---

## 2. Pure Business Logic Contracts (`@case`)

Verify deterministic domain functions in TypeScript directly inside their doc comment — executed in Node/V8 in milliseconds without Jest or Vitest boilerplate:

```ts
/**
 * Computes the next spaced-repetition interval in days.
 *
 * @case first_correct: (0, true) => 1
 * @case streak_growth: (3, true) => 7
 * @case lapse_resets:  (14, false) => 1
 * @case invalid_input: (-1, true) => throws "Invalid interval"
 */
export function nextInterval(currentDays: number, correct: boolean): number {
  if (currentDays < 0) throw new Error("Invalid interval");
  return correct ? Math.max(1, currentDays * 2 + 1) : 1;
}
```

Run with:
```bash
yanluo verify ./my-app --driver code-ui
```

---

## 3. Deterministic Client UI Sandboxes (`@ui.action` & `@effect`)

For interactive React / Next.js Client Components (`"use client"`), Yanluo can test **every** outcome — including rate limits, network failures, and rapid double-click race conditions — without spinning up a backend:

```ts
/**
 * @effect POST /api/newsletter
 * @returns.async within 2s
 *   ok:            { subscribed }
 *   invalid_email: { error }
 *   rate_limited:  { message }
 *   network_error
 */
export async function subscribeNewsletter(email: string) { /* ... */ }
```

```tsx
/**
 * @ui.action submit -> subscribeNewsletter
 *   ok:            show success
 *   invalid_email: show error(error), !subscribeNewsletter
 *   rate_limited:  show error(message)
 *   network_error: show error
 */
export function NewsletterForm() { /* ... */ }
```

### Static UI Checks (`yanluo check` — `UI_STATIC_DEFECT`)

| Code | What It Checks |
|---|---|
| `YANLUO101` | Component JSX has a real trigger (`<form onSubmit>` or `<button>`) |
| `YANLUO102` | Component code actually calls the bound `@effect` / function |
| `YANLUO103` | Every union outcome declared by the effect is handled in component branches |
| `YANLUO104` | Every declared `show <slot>` has a matching DOM slot/role (`role="alert"`, `data-testid`) |
| `YANLUO106` | Async submit handlers reliably reset loading state (`finally`, `useTransition`, `useActionState`, or `handleSubmit`) |

### Deterministic Runtime Sandbox (`yanluo verify --driver code-ui` — `UI_RUNTIME_DEFECT`)

`runtimes/code-ui-driver` bundles the component with `esbuild` + `happy-dom`, intercepts `subscribeNewsletter` (or `fetch`), and replays every declared branch + a **rapid double-click race check** to guarantee the submit button locks while pending.

---

## 4. Contract Snapshots & Silent Drift Detection (`yanluo snapshot`)

Lock a cryptographic hash (SHA-256) of your public contracts (`@state`, `@http`, `@story`, `@ui.action`, `@case`, API routes, pages) into `yanluo.snapshot.json`:

```bash
# Create or update the baseline snapshot
yanluo snapshot ./my-app --update

# Fail CI if any public contract silently changed without an intentional update
yanluo check ./my-app --snapshot
```

When a contract changes unexpectedly, Yanluo emits `SNAPSHOT_DRIFT` with an exact diff of added/removed/modified contracts.

---

## 5. Living Product Documentation (`yanluo docs`)

Generate human-readable product documentation directly from your verified source code — automatically hydrated with the latest pass/fail results from `.yanluo/history.sqlite`:

```bash
# Markdown (great for GitHub / Notion / docs sites)
yanluo docs ./my-app --format md --out docs/product-spec.md

# Self-contained interactive HTML report
yanluo docs ./my-app --format html --out docs/product-spec.html
```

Living docs include:
- Feature-grouped `@story` journeys with step-by-step specs and verification badges
- API inventory & `@http` contracts
- System state invariants (`@state` / `@always`) with Mermaid state diagrams
- Coverage gaps (untested pages, APIs, and interactive components)

---

## 6. Runtime Trace Verification (`yanluo trace`)

Verify passive production/staging JSONL traces emitted by `runtimes/trace-sdk` against your `@state`, `@always`, `@eventually`, and `@assumes` contracts:

```bash
yanluo trace ./my-app --input traces.jsonl --export-repro repro.json
```

Yanluo distinguishes between:
- **`ENVIRONMENT_DRIFT`** — An `@assumes` assumption was violated in production (e.g., upstream DB/auth latency exceeded `2000ms`).
- **`RUNTIME_BUG`** — All `@assumes` held, yet an `@always` or `@eventually` contract was violated — exporting a minimal reproducible scenario to `repro.json`.

---

## 7. Blame Layers Reference

Every Yanluo failure is attributed to one strict layer so humans and AI agents fix upstream root causes first:

1. **`SPEC_DEFECT`** — Contradictory invariants, duplicate outcomes, missing route references, or unhandled union variants.
2. **`SNAPSHOT_DRIFT`** — Public contract changed relative to `yanluo.snapshot.json`.
3. **`UI_STATIC_DEFECT`** — Component JSX/TSX does not implement its declared `@ui.action` contract.
4. **`UI_RUNTIME_DEFECT`** — Deterministic UI sandbox observed wrong DOM state, stuck spinner, or double-submit race.
5. **`BACKEND_DEFECT`** — Live HTTP endpoint returned wrong status, missed JSON fields, or breached `within` latency SLA.
6. **`BROWSER_DEFECT`** — Real Playwright browser run failed a `@story` step, threw a JS exception, logged `console.error`, failed network requests, or overflowed horizontally.
7. **`ENVIRONMENT_DRIFT`** / **`RUNTIME_BUG`** — Passive runtime trace analysis results.
