# Yanluo

**Yanluo** is an open-source, multi-layer verification engine built in **Rust** for modern web applications and AI-assisted development workflows.

Instead of maintaining disconnected unit tests, API checks, flaky E2E suites, and outdated documentation, Yanluo lets you write **co-located verification contracts** directly next to your production code — and automatically verifies your app across static analysis, deterministic UI sandboxes, live HTTP APIs, and real browsers (**Chromium, Firefox, and WebKit/Safari**).

---

## What is Yanluo?

Yanluo turns your codebase into a single, executable source of truth:

- **Zero-Annotation Discovery:** Point `yanluo` at an existing project and immediately discover pages, dynamic routes, API endpoints, interactive components, and coverage gaps — without writing a single test first.
- **Co-Located Native Contracts:** Express expected behavior right where the code lives using **native language comments** (`//`, `///`, `/* */`, `/** */`, `#`, `"""..."""`, `@doc """..."""`):
  - `@case` — Pure business logic contracts above domain functions.
  - `@http` — Live HTTP/API status, latency, and JSON schema contracts above route handlers.
  - `@state` / `@always` / `@eventually` — Formal SAT-checked system state invariants in any language.
  - `@ui.action` & `@effect` — Deterministic UI branch & race-condition contracts above interactive client components (no backend required).
  - `@story` & `@cleanup` — Real end-to-end user journeys placed **directly at the end inside your handler/controller/LiveView/page functions** (no separate story file and no manual `@target` needed), executed in real browsers with guaranteed `try / finally` cleanup and variable capture.
- **Modular Architecture:**
  - **Runtime Plugins (All 6+ Ecosystems):** Auto-detects **Node.js (Express / Fastify / Hono / Koa)**, **Next.js (App Router)**, **PHP (Laravel / Symfony / Slim)**, **Elixir (Phoenix / LiveView)**, **Python (FastAPI / Django / Flask)**, **Rust (Axum / Actix-Web / Rocket)**, **Go (`net/http` / Chi / Gin / Echo / Fiber)**, and **Generic TypeScript** — overridable via `yanluo.config.json`.
  - **Browser Matrix:** Pluggable Playwright adapters for **Chromium**, **Firefox**, and **WebKit (Safari)** with live screencast, network inspection, console/hydration checks, and layout overflow detection.
  - **Extensible Engines & Protocol:** Built-in engines (`yanluo-core`, `http-api`, `browser-e2e`) plus an open JSON-RPC 2.0 protocol (`yanluo-driver-v1`) for custom external drivers (e.g., Unity, mobile, or custom harnesses).
- **Strict Blame Attribution:** Every failure is attributed to an exact layer (`SPEC_DEFECT` → `SNAPSHOT_DRIFT` → `UI_STATIC_DEFECT` → `UI_RUNTIME_DEFECT` → `BACKEND_DEFECT` → `BROWSER_DEFECT` → `ENVIRONMENT_DRIFT` / `RUNTIME_BUG`).
- **Built for Humans & AI Agents:**
  - **Interactive Workbench (`yanluo workbench`):** Local web UI with live browser previews, watch mode, coverage gap explorer, and SQLite run history (`.yanluo/history.sqlite`).
  - **Living Product Documentation (`yanluo docs`):** Generates Markdown or HTML product specs hydrated with real verification results.
  - **AI-First Logs (`.yanluo/logs/`):** Automatically writes token-efficient triage logs (`failures.md`, `last-run.json`, `events.jsonl`) so AI coding agents can read failures and fix root causes immediately.

---

## Installation

### Prerequisites

- **Rust** (1.78+ / Cargo) — [rustup.rs](https://rustup.rs)
- **Node.js** (18+ / npm) — required for the Code-UI and Playwright Browser drivers

### 1. Install the `yanluo` CLI

Download a prebuilt binary for Linux, macOS, or Windows from [GitHub Releases](https://github.com/dev-creations/yanluo.io/releases), or build from source:

```bash
git clone https://github.com/dev-creations/yanluo.io.git
cd yanluo

# Install the `yanluo` binary into your Cargo bin path (~/.cargo/bin)
cargo install --path crates/yanluo-cli

# Or build locally without installing globally
cargo build --release -p yanluo-cli
```

Verify the installation:

```bash
yanluo --help
```

### 2. Install Driver Dependencies

Install the Node.js dependencies for the deterministic UI sandbox and Playwright browser runner:

```bash
# Deterministic Code-UI driver & Workbench assets
npm --prefix runtimes/code-ui-driver install

# Multi-browser Playwright driver (Chromium, Firefox, WebKit/Safari)
npm --prefix runtimes/browser-driver install
npx --prefix runtimes/browser-driver playwright install chromium
# Optional: add Firefox and WebKit (Safari engine)
npx --prefix runtimes/browser-driver playwright install firefox webkit
```

### 3. Optional: Install the AI Agent Skill

Yanluo ships with an open [Agent Skill](skills/yanluo/SKILL.md) so AI coding agents (Claude Code, Codex, Cursor, Antigravity, Gemini CLI) know how to author contracts, run targeted checks, and triage `.yanluo/logs/failures.md`:

```bash
npx skills add dev-creations/yanluo.io --skill yanluo
```

Or copy it manually to your skills directory:

```bash
cp -r ./skills/yanluo ~/.agents/skills/yanluo
```

---

## Usage

### 1. Discover an Existing Project (Zero Setup)

Run `discover` on any supported repository to inspect detected runtime, routes, APIs, components, and test coverage:

```bash
yanluo discover ./my-app
```

### 2. Launch the Interactive Workbench

Open the local Workbench UI to explore routes, run single checks or full suites, inspect live browser screenshots/network logs, configure plugins, and enable watch mode:

```bash
yanluo workbench ./my-app --port 4174
```

Then open [http://127.0.0.1:4174](http://127.0.0.1:4174) in your browser.

### 3. Write Co-Located Contracts

#### Pure Business Logic (`@case`)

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

#### HTTP / API Route Contract (`@http`)

```ts
/**
 * @http POST /api/decks within 2s
 *   unauthorized: status 401, body { "name": "Deck A" }, fields { error }
 */
export async function POST(request: Request) { ... }
```

#### Deterministic Client UI Contract (`@ui.action`)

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

#### Real Browser E2E User Story at the End of a Function (`@story` + `@cleanup`)

Place `@story` directly at the end inside your handler, controller, LiveView, or page function — Yanluo infers the route automatically in **Node.js, PHP, Elixir, Python, Rust, Go**, and **Next.js**:

```rust
// Rust (Axum) — see examples/ for Node.js, PHP, Elixir, Python, Rust & Go
pub async fn tasks_page() -> Html<&'static str> {
    Html(r#"<h1 data-testid="tasks-heading">Tasks</h1>..."#)

    // @story Create and clean up a task
    // @feature Tasks
    // @step expect visible "tasks-heading"
    // @step fill "task-title" = "Ship {{run_id}}"
    // @step submit
    // @step expect api POST /api/tasks -> 201 save taskId = response.id
    // @step expect text "Ship {{run_id}}"
    // @cleanup api DELETE /api/tasks/{{taskId}} -> 204
}
```

### 4. Run Verification from the CLI

```bash
# Static spec analysis + formal SAT model check (instant, Rust-only)
yanluo check ./my-app

# Snapshot public contracts and detect silent contract drift
yanluo snapshot ./my-app --update
yanluo check ./my-app --snapshot

# Deterministic Code-UI + business logic verification (no live server needed)
yanluo verify ./my-app --driver code-ui

# Live HTTP/API contract verification
yanluo verify ./my-app --driver http --base-url http://localhost:3000

# Real browser verification (all routes & @story flows)
yanluo verify ./my-app --driver browser --base-url http://localhost:3000

# Fast targeted run for a single route or story during development
yanluo verify ./my-app --driver browser --base-url http://localhost:3000 --only-route /en/decks
yanluo verify ./my-app --driver browser --base-url http://localhost:3000 --only-story story_create_deck

# Full CI/CD pipeline with JUnit XML and Markdown summary
yanluo verify ./my-app --driver all --base-url http://localhost:3000 \
  --ci --junit yanluo-junit.xml --summary yanluo-summary.md

# Generate living, verified product documentation
yanluo docs ./my-app --format html --out docs/product-spec.html

# Verify production JSONL runtime traces and export minimal repro scenarios
yanluo trace ./my-app --input traces.jsonl --export-repro repro.json
```

### 5. Try the Included Examples & Playground

Explore lightweight, dependency-free examples for all 6 backend ecosystems in [`examples/`](examples/README.md) (`nodejs`, `php`, `elixir`, `python`, `rust`, `go`) or the full Next.js App Router playground in `playground/nextjs-register`:

```bash
# Run instant discovery & formal check on any language example
cargo run -p yanluo-cli -- discover ./examples/rust
cargo run -p yanluo-cli -- check ./examples/python
cargo run -p yanluo-cli -- check ./examples/elixir
cargo run -p yanluo-cli -- check ./examples/php
cargo run -p yanluo-cli -- check ./examples/go
cargo run -p yanluo-cli -- check ./examples/nodejs

# Full Next.js + deterministic UI sandbox playground
cargo run -p yanluo-cli -- check ./playground/nextjs-register
cargo run -p yanluo-cli -- verify ./playground/nextjs-register
cargo run -p yanluo-cli -- workbench ./playground/nextjs-register --port 4173
```

### 6. Project Configuration (`yanluo.config.json`)

Create an `yanluo.config.json` in your project root (or configure it directly from the Workbench Settings UI) to override auto-detected runtimes, select browsers, configure auth plugins, or customize storage/AI log directories:

```json
{
  "schema_version": 2,
  "storage": {
    "dir": ".yanluo",
    "auto_gitignore": true,
    "logs_enabled": true,
    "logs_dir": null
  },
  "plugins": {
    "runtime": {
      "adapter": "auto",
      "modules": {}
    },
    "engines": [
      { "id": "yanluo-core", "name": "Yanluo Core", "kind": "yanluo-core", "enabled": true },
      { "id": "http-api", "name": "HTTP / API Engine", "kind": "http-api", "enabled": true, "mode": "live_http", "base_url": "http://localhost:3000" },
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
    ],
    "auth": {
      "plugin": "cookie-login",
      "enabled": true,
      "base_url": "http://localhost:3000",
      "sign_in_path": "/api/auth/sign-in/email",
      "session_path": "/api/auth/get-session",
      "sign_out_path": "/api/auth/sign-out"
    }
  },
  "accounts": [
    { "id": "guest", "label": "Guest (Anonymous)", "role": "guest", "auth": "none" },
    { "id": "admin", "label": "Admin", "role": "admin", "auth": "env", "email_env": "YANLUO_ADMIN_EMAIL", "password_env": "YANLUO_ADMIN_PASSWORD" }
  ]
}
```

> Never store plaintext credentials in `yanluo.config.json` — reference `.env` keys via `email_env`, `password_env`, or `token_env`.

---

## Project Structure

- `crates/` — Rust workspace (8 crates):
  - `yanluo-ir` — Canonical `SpecIR`, diagnostics, blame layers, dynamic route matching, config (`yanluo.config.json`), and contract snapshots (`yanluo.snapshot.json`)
  - `yanluo-analyzer` — Native Rust TS/TSX parser (`oxc_parser`), universal native comment & in-function story extractor (`//`, `///`, `/* */`, `#`, docstrings), modular runtime plugins (`nextjs-app-router`, `nodejs`, `php-laravel`, `elixir-phoenix`, `python-fastapi-django`, `rust-web`, `go-http`, `generic-ts`), and overlay merger
  - `yanluo-model-checker` — Pure Rust SAT/domain model checker (`YANLUO001`–`YANLUO012`, `YANLUO101`–`YANLUO106`) and reusable expression evaluator
  - `yanluo-driver-proto` — Unified JSON-RPC 2.0 protocol (`yanluo-driver-v1`), `VerificationDriver` trait, and `StdioJsonRpcDriver`
  - `yanluo-driver-http` — Native Rust HTTP/1.1 API driver (`BACKEND_DEFECT`)
  - `yanluo-driver-runtime` — Passive runtime trace & invariant verifier (`ENVIRONMENT_DRIFT` vs `RUNTIME_BUG` + repro export)
  - `yanluo-engine` — Modular `EngineRegistry`, blame pipeline, coverage analysis, living docgen, SQLite history (`.yanluo/history.sqlite`), AI agent logs (`.yanluo/logs/`), CI reports, snapshots, and Workbench server
  - `yanluo-cli` — `yanluo` CLI binary (`discover`, `check`, `snapshot`, `verify`, `trace`, `workbench`, `docs`)
- `runtimes/` — Pluggable execution drivers & SDKs:
  - `runtimes/code-ui-driver/` — Deterministic Next.js/React bundler (`esbuild`), virtual shims, effect interception, headless logic/UI/API verifiers, auth plugins, and TypeScript-checked Workbench UI
  - `runtimes/browser-driver/` — Modular Playwright driver for Chromium, Firefox, and WebKit/Safari with live screencast, `@story` execution, and `@cleanup`
  - `runtimes/trace-sdk/` — Lightweight runtime trace SDK emitting `yanluo-driver-v1` JSONL events
  - `runtimes/examples/` — Reference external JSON-RPC driver (`mock-external-driver.mjs`)
- `skills/yanluo/` — Installable AI Agent Skill ([SKILL.md](skills/yanluo/SKILL.md) and [contract-syntax.md](skills/yanluo/references/contract-syntax.md))
- `examples/` — Lightweight, dependency-free native comment examples for [Node.js, PHP, Elixir, Python, Rust, and Go](examples/README.md)
- `docs/` — [Documentation Hub](docs/README.md): [Platforms](docs/PLATFORMS.md), [API Tests](docs/API_TESTS.md), [Browser E2E](docs/BROWSER_E2E.md), [Stories & Cleanup](docs/STORIES.md), [Contracts & Model Check](docs/CONTRACTS_AND_CHECK.md), [Architecture](docs/ARCHITECTURE.md), and [Driver Protocol (`yanluo-driver-v1`)](docs/DRIVER_PROTOCOL.md)
- `playground/` — Self-contained sample projects and non-invasive contract overlays

---

## Documentation

- [**Documentation Hub**](docs/README.md)
- [Supported Platforms & Native Comments (PHP, Elixir, Node.js, Python, Rust, Go)](docs/PLATFORMS.md)
- [API Testing (`@http` & Live HTTP)](docs/API_TESTS.md)
- [Browser E2E Testing (Playwright)](docs/BROWSER_E2E.md)
- [User Stories (`@story`) & Automatic `@cleanup`](docs/STORIES.md)
- [Contracts, SAT Model Checking, Snapshots & Living Docs](docs/CONTRACTS_AND_CHECK.md)
- [Architecture Overview](docs/ARCHITECTURE.md)
- [Driver Protocol (`yanluo-driver-v1`) & SDK](docs/DRIVER_PROTOCOL.md)
- [Compact Contract & CLI Reference](skills/yanluo/references/contract-syntax.md)

## Versioning & Releases

Yanluo follows [Conventional Commits](https://www.conventionalcommits.org/) and [Semantic Versioning](https://semver.org/). Releases are automated via [Release Please](https://github.com/googleapis/release-please):

- Pushing `fix:`, `feat:`, or `BREAKING CHANGE` commits to `main` automatically opens/updates a Release PR that bumps `Cargo.toml` (all workspace crates), `runtimes/*/package.json`, `version.txt`, and `CHANGELOG.md`.
- Merging the Release PR creates a `vX.Y.Z` Git tag, publishes the GitHub Release, and builds + attaches cross-platform `yanluo` CLI binaries (Linux, macOS, Windows) with SHA-256 checksums.

## License

Licensed under the [MIT License](LICENSE).
