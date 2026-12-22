---
name: yanluo
description: Write, run, and debug Yanluo verification contracts (`@case`, `@ui.action`, `@http`, `@state`, `@story`, `@cleanup`) and living product documentation across Node.js, TypeScript/Next.js, PHP, Elixir, Python, Rust, and Go projects. Use whenever adding tests, documenting user stories, verifying routes/APIs/business logic, fixing Yanluo failures, or configuring `yanluo.config.json`.
---

# Yanluo — AI Verification Workflow & Contract Authoring

Yanluo turns **co-located native language comments** (`//`, `///`, `/* */`, `/** */`, `#`, Python `"""..."""`, Elixir `@doc """..."""`) inside your production codebase (**Node.js, TypeScript/Next.js, PHP, Elixir, Python, Rust, Go**) into executable verification across four layers — and generates living product docs (`yanluo docs`) from the same source of truth:

1. **Pure Business Logic (`@case`) & Formal Invariants (`@state` / `@always`)** — directly above domain functions/types.
2. **HTTP / API Contracts (`@http`)** — directly above route handlers/controllers in any supported language.
3. **Deterministic UI Branch Contracts (`@ui.action`)** — directly above interactive React/Next.js Client Components (`"use client"`) to verify error/loading/race states without a backend.
4. **Real Browser E2E User Stories (`@story` + `@cleanup`)** — placed **directly at the end inside your handler, controller, LiveView, or page function** (no extra file or `@target` needed), executed in real Playwright browsers (Chromium, Firefox, WebKit/Safari) against the live app.

> Read `references/contract-syntax.md` for the complete tag, assertion, config, and CLI reference.

---

## 1. Choose the Right Contract Layer

| What you are verifying | Where to put it | Tag | Runs in |
|---|---|---|---|
| Pure calculation, validation, parser, SRS, pricing, permissions | Above exported function in `lib/**` | `@case` | Yanluo Core (Node/V8, <1s) |
| API status codes, auth guards (`401`/`403`), JSON response fields | Above `GET`/`POST`/`DELETE` in `app/api/**/route.ts` | `@http` | HTTP / API Engine |
| Form validation, submit lock, double-click race, backend error UI states | Above `"use client"` component | `@ui.action` + `@effect` | Yanluo Core Sandbox (no backend) |
| Real user journey, RSC rendering, auth redirects, DB mutations (CRUD) | Above default export in `app/**/page.tsx` | `@story` (+ `@cleanup`) | Real Chromium (Playwright) |

**Golden Rules:**
- **Always co-locate using native comments.** Prefer placing `@story` at the end inside the page/controller/LiveView/handler function where the journey starts (Yanluo auto-resolves the route without `@target`), `@case` on the function it verifies, `@http` on the route handler. Never create detached spec files unless the target repo must remain untouched (in which case use `--overlay`).
- **Prefer real journeys over shallow smoke checks.** If a page creates, edits, or deletes data, write a full mutating `@story` with `{{run_id}}`, variable capture (`:param` or `save var = response.path`), and guaranteed `@cleanup` — not just `expect visible "main"`.
- **Every mutating `@story` MUST define `@cleanup`.** Cleanup steps run inside `try / finally` even when an earlier step fails, leaving zero orphan test records.
- **Never target hidden sentinel elements** (`<span hidden />` or `display:none`) with `expect visible`. Target real user-visible elements (`data-testid`, headings, inputs, buttons).

---

## 2. Standard Agent Loop (CLI + AI Logs)

Yanluo automatically writes token-efficient, machine-readable logs after every CLI, Workbench, or Watch run to `.yanluo/logs/` (configurable via `yanluo.config.json -> storage`):
- **`.yanluo/logs/failures.md`** — Start here! Lists only failed checks, blame layer, file/route, screenshot path, and exact 1-line repro command.
- **`.yanluo/logs/last-run.json`** — Structured summary (totals, coverage, runtime, browsers, failures array).
- **`.yanluo/logs/events.jsonl`** — Bounded append-only run log (last 200 runs).

Follow this fast feedback loop whenever writing or fixing tests:

```bash
# 0. If a human or watch run just failed, read the compact AI triage log first:
cat .yanluo/logs/failures.md

# 1. Discover existing routes, APIs, components & coverage gaps (Next.js, Python FastAPI/Django, PHP Laravel, Generic TS)
yanluo discover .

# 2. Check static spec & UI consistency (instant, Rust-only)
yanluo check .

# 3. Fast targeted verification of just the route or story you touched (~3-10s)
yanluo verify . --driver browser --base-url http://localhost:3000 --only-story story_my_story_slug
# or by route:
yanluo verify . --driver browser --base-url http://localhost:3000 --only-route /en/decks

# 4. Run logic + UI contracts + APIs (without full browser sweep)
yanluo verify . --driver code-ui --ci

# 5. Full CI verification with JUnit & Markdown summary
yanluo verify . --driver all --base-url http://localhost:3000 --ci --junit yanluo-junit.xml --summary yanluo-summary.md
```

Use `--json` when you need machine-readable check details, blame layers, and failure diagnostics.

---

## 3. Copy-Paste Contract Patterns

### A. Mutating E2E User Story with Automatic `@cleanup` (on `page.tsx`)

```tsx
/**
 * @story Create, rename, verify in list & auto-delete deck
 * @feature Decks
 * @as admin
 * @step expect visible "decks-page-title"
 * @step fill "deck-create-input" = "Yanluo Deck {{run_id}}"
 * @step click "deck-create-submit"
 * @step expect route "/en/decks/:deckId"
 * @step expect visible "deck-detail"
 * @step fill "deck-rename-input" = "Yanluo Renamed {{run_id}}"
 * @step click "deck-rename-submit"
 * @step goto "/en/decks"
 * @step expect text "Yanluo Renamed {{run_id}}"
 * @cleanup goto "/en/decks"
 * @cleanup click "deck-delete-{{deckId}}"
 * @cleanup expect !visible "deck-row-{{deckId}}"
 */
export default async function DecksPage() { ... }
```

### B. REST API Mutation Story with JSON Response Capture & API `@cleanup`

```tsx
/**
 * @story Create item via UI and clean up via authenticated DELETE API
 * @feature Items
 * @as user
 * @step fill "item-title" = "Test {{run_id}}"
 * @step submit
 * @step expect api POST /api/items -> 201 save itemId = response.item.id
 * @step expect text "Test {{run_id}}"
 * @cleanup api DELETE /api/items/{{itemId}} -> 204
 */
```

- `save <var> = response.<dot.path>` extracts values from same-origin JSON responses.
- `expect route "/path/:varName"` extracts dynamic URL path segments (ideal for Next.js Server Action redirects).
- Built-in template variables: `{{run_id}}` (unique short ID per run) and `{{timestamp}}`.
- If a step fails before a variable is captured, dependent `@cleanup` steps referencing `{{var}}` are cleanly skipped instead of sending broken requests.

### C. Pure Business Logic (`@case`)

```ts
/**
 * Calculates next SRS interval in days.
 *
 * @case first_correct: (0, true) => 1
 * @case streak_growth: (3, true) => 7
 * @case lapse_resets:  (14, false) => 1
 * @case negative_days: (-1, true) => throws "Invalid interval"
 */
export function nextInterval(currentDays: number, correct: boolean): number { ... }
```

### D. API Route Contract (`@http` on `app/api/**/route.ts`)

```ts
/**
 * @http POST /api/decks within 2s
 *   unauthorized: status 401, body { "name": "HSK 1", "vocableId": 1 }, fields { error }
 */
export async function POST(request: Request) { ... }
```

### E. Deterministic UI Action Contract (`@ui.action` on `"use client"` component)

```tsx
/**
 * @ui.action submit -> subscribeNewsletter
 *   ok:            show success
 *   invalid_email: show error, !subscribeNewsletter
 *   rate_limited:  show error(message)
 *   network_error: show error
 */
export function NewsletterForm() { ... }
```

---

## 4. Triaging Failures by Blame Layer

Yanluo attributes every defect to a strict layer — fix upstream defects first:

1. **`SPEC_DEFECT`**: Contradictory `@always` / `@param` / `@throws` or missing union variant in contracts.
2. **`SNAPSHOT_DRIFT`**: Public contract changed compared to `yanluo.snapshot.json`. Review intentionally, then run `yanluo snapshot . --update`.
3. **`UI_STATIC_DEFECT`**: Component JSX is missing a trigger, alert slot, effect call, or branch handling declared in `@ui.action`.
4. **`UI_RUNTIME_DEFECT`**: Sandbox execution detected a wrong DOM outcome, stuck loading state, or double-click race condition.
5. **`BACKEND_DEFECT`**: Live HTTP/API route returned an unexpected status, exceeded `within`, or missed declared JSON fields.
6. **`BROWSER_DEFECT`**: Real browser run (Chromium, Firefox, or WebKit/Safari) detected a failed `@story` assertion, uncaught JS exception, `console.error` (e.g., Next.js `<Suspense>` boundary missing around runtime `params`/`cookies()`/`headers()`), 5xx response, horizontal overflow, or stalled loading skeletons.

---

## 5. Configuration, Multi-Browser, Runtimes & Living Docs

- Project config lives in `yanluo.config.json` (schema v2). Never hardcode real passwords or secrets in `yanluo.config.json` — reference `.env` keys via `email_env` / `password_env` / `token_env`.
- **Runtimes (`plugins.runtime.adapter`):** `"auto"` (default) auto-detects **Next.js App Router** (`nextjs-app-router`), **Node.js** (`nodejs`), **PHP Laravel / Symfony / Slim** (`php-laravel`), **Elixir Phoenix / LiveView** (`elixir-phoenix`), **Python FastAPI / Django / Flask** (`python-fastapi-django`), **Rust Axum / Actix / Rocket** (`rust-web`), **Go HTTP** (`go-http`), or **Generic TypeScript** (`generic-ts`) — and can be overridden explicitly.
- **Multi-Browser Matrix (`plugins.engines[].browsers`):** Configure `["chromium"]`, `["chromium", "firefox"]`, or `["chromium", "firefox", "webkit"]` (WebKit = Safari engine).
- **Storage & AI Logs (`storage`):** Defaults to `.yanluo/` (auto-gitignored via `.yanluo/.gitignore`) with SQLite history at `.yanluo/history.sqlite` and AI logs at `.yanluo/logs/{failures.md,last-run.json,events.jsonl}`. Override via `storage.dir`, `storage.logs_dir`, `storage.logs_enabled`, or `storage.auto_gitignore`.
- Generate living product documentation hydrated with the latest SQLite run:
  ```bash
  yanluo docs . --format html --out docs/product-spec.html
  yanluo docs . --format md --out docs/product-spec.md
  ```
