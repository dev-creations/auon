# Browser E2E Testing (Playwright Multi-Browser)

Yanluo's Browser Engine (`runtimes/browser-driver`) runs real **Chromium**, **Firefox**, and **WebKit (Safari)** instances via Playwright against any running web application — whether rendered by **Next.js, Node.js, PHP/Laravel, Elixir/Phoenix LiveView, Python/FastAPI/Django, Rust/Axum, or Go**.

---

## 1. Setup

Install the Playwright driver and browser binaries once:

```bash
npm --prefix runtimes/browser-driver install
npx --prefix runtimes/browser-driver playwright install chromium

# Optional: also install Firefox and WebKit (Safari engine)
npx --prefix runtimes/browser-driver playwright install firefox webkit
```

---

## 2. Zero-Annotation Page Health Checks

Every discovered page route (`spec.pages`) is automatically verified in a real browser — even before you write a single `@story`:

| Automatic Health Check | What It Catches | Blame Layer |
|---|---|---|
| **HTTP Response Status** | `4xx` / `5xx` page crashes (unless `@step expect not_found`) | `BROWSER_DEFECT` |
| **Uncaught Page Exceptions** | Runtime `TypeError`, `ReferenceError`, unhandled rejections | `BROWSER_DEFECT` |
| **Console Errors** | `console.error(...)`, React hydration mismatches, missing Suspense boundaries | `BROWSER_DEFECT` |
| **Failed Network Requests** | Broken API calls (`>= 400`), aborted/failed asset loads | `BROWSER_DEFECT` |
| **Layout Overflow Detection** | Unintended horizontal scrollbars (`scrollWidth > clientWidth`) | `BROWSER_DEFECT` |
| **Stalled Loading Skeletons** | Spinners or skeleton placeholders that never settle | `BROWSER_DEFECT` |

Dynamic route segments (`[id]`, `{id}`, `:id`, `<id>`) are automatically materialized to safe probe URLs during discovery sweeps, or tested with real IDs inside `@story` journeys.

---

## 3. Running Browser E2E Tests

Start your web server, then run:

```bash
# Run all discovered pages + all @story flows
yanluo verify ./my-app --driver browser --base-url http://localhost:3000

# Fast targeted run while working on one page (~3–8s)
yanluo verify ./my-app --driver browser --base-url http://localhost:3000 --only-route /tasks

# Fast targeted run for a single @story by ID
yanluo verify ./my-app --driver browser --base-url http://localhost:3000 --only-story story_create_and_clean_up_a_task
```

---

## 4. Configuring Multi-Browser Matrix & Concurrency

Configure the browser engine in `yanluo.config.json`:

```json
{
  "schema_version": 2,
  "plugins": {
    "engines": [
      {
        "id": "browser-e2e",
        "name": "Browser Engine (Playwright)",
        "kind": "browser",
        "enabled": true,
        "mode": "headless",
        "browsers": ["chromium", "firefox", "webkit"],
        "base_url": "http://localhost:3000",
        "scope": "all_pages",
        "include_stories": true,
        "concurrency": 4
      }
    ]
  }
}
```

Key options:
- `browsers`: Any subset of `["chromium", "firefox", "webkit"]`.
- `mode`: `"headless"` (default, CI-friendly) or `"headed"` (visible browser window).
- `scope`: `"all_pages"` (checks every discovered page + stories) or `"stories_only"` (runs only `@story` journeys).
- `include_stories`: `true` to execute all co-located `@story` blocks.
- `concurrency`: Number of parallel browser pages/workers (default `4`).

---

## 5. Auth Context Isolation (`@as guest|user|admin`)

Each role declared in `accounts` gets its own isolated Playwright `BrowserContext` (separate cookies, `localStorage`, and session state):

- Stories without `@as` (or `@as guest`) run in a clean unauthenticated context.
- Stories with `@as user` or `@as admin` authenticate once via the configured `plugins.auth` plugin and reuse that isolated context — including during `@cleanup api ...` calls so authenticated `DELETE` requests work automatically.

---

## 6. Interactive Workbench & Live Screencast

Launch the local Workbench to watch browser checks run live:

```bash
yanluo workbench ./my-app --port 4173
```

In the Workbench UI you can:
- Watch live browser frames and inspect full-page failure screenshots.
- Inspect every network request/response, console message, and step timing.
- Re-run a single route or `@story` with one click.
- Enable **Watch Mode** so saving a handler, controller, LiveView, or component automatically re-runs only the affected engine (`http-api` or `browser`).

---

## 7. CI/CD Reports & AI Triage Logs

Combine all layers in CI with JUnit XML, GitHub/Markdown summary, and JSON reports:

```bash
yanluo verify ./my-app --driver all --base-url http://localhost:3000 \
  --ci \
  --junit yanluo-junit.xml \
  --summary yanluo-summary.md \
  --json-report yanluo-report.json
```

After every CLI, Workbench, or Watch run, Yanluo also writes compact AI-friendly logs into `.yanluo/logs/`:
- `.yanluo/logs/failures.md` — Only failed checks, blame layer, route/file, screenshot path, and exact 1-line repro command.
- `.yanluo/logs/last-run.json` — Structured JSON summary.
- `.yanluo/logs/events.jsonl` — Append-only run history (last 200 runs).
