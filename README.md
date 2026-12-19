# Auon

**Auon** is an open-source, multi-layer verification engine built in **Rust** for modern web applications and AI-assisted development workflows.

Instead of maintaining disconnected unit tests, API checks, flaky E2E suites, and outdated documentation, Auon lets you write **co-located verification contracts** directly next to your production code — and automatically verifies your app across static analysis, deterministic UI sandboxes, live HTTP APIs, and real browsers (**Chromium, Firefox, and WebKit/Safari**).

---

## What is Auon?

Auon turns your codebase into a single, executable source of truth:

- **Zero-Annotation Discovery:** Point `auon` at an existing project and immediately discover pages, dynamic routes, API endpoints, interactive components, and coverage gaps — without writing a single test first.
- **Co-Located Contracts:** Express expected behavior right where the code lives using lightweight JSDoc tags:
  - `@case` — Pure business logic contracts above domain functions.
  - `@http` — Live HTTP/API status, latency, and JSON schema contracts above route handlers.
  - `@ui.action` & `@effect` — Deterministic UI branch & race-condition contracts above interactive client components (no backend required).
  - `@story` & `@cleanup` — Real end-to-end user journeys co-located on page components, executed in real browsers with guaranteed `try / finally` cleanup and variable capture.
- **Modular Architecture:**
  - **Runtime Plugins:** Auto-detects **Next.js (App Router)**, **Go (net/http / Gin / Chi)**, **Elixir (Phoenix / LiveView)**, **Python (FastAPI / Django)**, **PHP (Laravel)**, and **Generic TypeScript** — overridable via `auon.config.json`.
  - **Browser Matrix:** Pluggable Playwright adapters for **Chromium**, **Firefox**, and **WebKit (Safari)** with live screencast, network inspection, console/hydration checks, and layout overflow detection.
  - **Extensible Engines & Protocol:** Built-in engines (`auon-core`, `http-api`, `browser-e2e`) plus an open JSON-RPC 2.0 protocol (`auon-driver-v1`) for custom external drivers (e.g., Unity, mobile, or custom harnesses).
- **Strict Blame Attribution:** Every failure is attributed to an exact layer (`SPEC_DEFECT` → `SNAPSHOT_DRIFT` → `UI_STATIC_DEFECT` → `UI_RUNTIME_DEFECT` → `BACKEND_DEFECT` → `BROWSER_DEFECT` → `ENVIRONMENT_DRIFT` / `RUNTIME_BUG`).
- **Built for Humans & AI Agents:**
  - **Interactive Workbench (`auon workbench`):** Local web UI with live browser previews, watch mode, coverage gap explorer, and SQLite run history (`.auon/history.sqlite`).
  - **Living Product Documentation (`auon docs`):** Generates Markdown or HTML product specs hydrated with real verification results.
  - **AI-First Logs (`.auon/logs/`):** Automatically writes token-efficient triage logs (`failures.md`, `last-run.json`, `events.jsonl`) so AI coding agents can read failures and fix root causes immediately.

---

## Installation

### Prerequisites

- **Rust** (1.78+ / Cargo) — [rustup.rs](https://rustup.rs)
- **Node.js** (18+ / npm) — required for the Code-UI and Playwright Browser drivers

### 1. Install the `auon` CLI

Download a prebuilt binary for Linux, macOS, or Windows from [GitHub Releases](https://github.com/dev-creations/auon/releases), or build from source:

```bash
git clone https://github.com/dev-creations/auon.git
cd auon

# Install the `auon` binary into your Cargo bin path (~/.cargo/bin)
cargo install --path crates/auon-cli

# Or build locally without installing globally
cargo build --release -p auon-cli
```

Verify the installation:

```bash
auon --help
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

Auon ships with an open [Agent Skill](skills/auon/SKILL.md) so AI coding agents (Claude Code, Codex, Cursor, Antigravity, Gemini CLI) know how to author contracts, run targeted checks, and triage `.auon/logs/failures.md`:

```bash
npx skills add dev-creations/auon --skill auon
```

Or copy it manually to your skills directory:

```bash
cp -r ./skills/auon ~/.agents/skills/auon
```

---

## Usage

### 1. Discover an Existing Project (Zero Setup)

Run `discover` on any supported repository to inspect detected runtime, routes, APIs, components, and test coverage:

```bash
auon discover ./my-app
```

### 2. Launch the Interactive Workbench

Open the local Workbench UI to explore routes, run single checks or full suites, inspect live browser screenshots/network logs, configure plugins, and enable watch mode:

```bash
auon workbench ./my-app --port 4174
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

#### Real Browser E2E User Story with Automatic `@cleanup` (`@story`)

```tsx
/**
 * @story Create, rename, and delete a deck
 * @feature Decks
 * @as admin
 * @step expect visible "decks-page-title"
 * @step fill "deck-create-input" = "Auon Deck {{run_id}}"
 * @step click "deck-create-submit"
 * @step expect route "/en/decks/:deckId"
 * @step expect text "Auon Deck {{run_id}}"
 * @cleanup api DELETE /api/decks/{{deckId}} -> 204
 */
export default async function DecksPage() { ... }
```

### 4. Run Verification from the CLI

```bash
# Static spec analysis + formal SAT model check (instant, Rust-only)
auon check ./my-app

# Snapshot public contracts and detect silent contract drift
auon snapshot ./my-app --update
auon check ./my-app --snapshot

# Deterministic Code-UI + business logic verification (no live server needed)
auon verify ./my-app --driver code-ui

# Live HTTP/API contract verification
auon verify ./my-app --driver http --base-url http://localhost:3000

# Real browser verification (all routes & @story flows)
auon verify ./my-app --driver browser --base-url http://localhost:3000

# Fast targeted run for a single route or story during development
auon verify ./my-app --driver browser --base-url http://localhost:3000 --only-route /en/decks
auon verify ./my-app --driver browser --base-url http://localhost:3000 --only-story story_create_deck

# Full CI/CD pipeline with JUnit XML and Markdown summary
auon verify ./my-app --driver all --base-url http://localhost:3000 \
  --ci --junit auon-junit.xml --summary auon-summary.md

# Generate living, verified product documentation
auon docs ./my-app --format html --out docs/product-spec.html

# Verify production JSONL runtime traces and export minimal repro scenarios
auon trace ./my-app --input traces.jsonl --export-repro repro.json
```

### 5. Try the Included Playground

You can test Auon immediately against the bundled sample Next.js app in `playground/nextjs-register`:

```bash
cargo run -p auon-cli -- check ./playground/nextjs-register
cargo run -p auon-cli -- verify ./playground/nextjs-register
cargo run -p auon-cli -- workbench ./playground/nextjs-register --port 4173
```

### 6. Project Configuration (`auon.config.json`)

Create an `auon.config.json` in your project root (or configure it directly from the Workbench Settings UI) to override auto-detected runtimes, select browsers, configure auth plugins, or customize storage/AI log directories:

```json
{
  "schema_version": 2,
  "storage": {
    "dir": ".auon",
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
      { "id": "auon-core", "name": "Auon Core", "kind": "auon-core", "enabled": true },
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
      "plugin": "better-auth",
      "enabled": true,
      "base_url": "http://localhost:3000",
      "sign_in_path": "/api/auth/sign-in/email",
      "session_path": "/api/auth/get-session",
      "sign_out_path": "/api/auth/sign-out"
    }
  },
  "accounts": [
    { "id": "guest", "label": "Guest (Anonymous)", "role": "guest", "auth": "none" },
    { "id": "admin", "label": "Admin", "role": "admin", "auth": "env", "email_env": "AUON_ADMIN_EMAIL", "password_env": "AUON_ADMIN_PASSWORD" }
  ]
}
```

> Never store plaintext credentials in `auon.config.json` — reference `.env` keys via `email_env`, `password_env`, or `token_env`.

---

## Project Structure

- `crates/` — Rust workspace (8 crates):
  - `auon-ir` — Canonical `SpecIR`, diagnostics, blame layers, dynamic route matching, config (`auon.config.json`), and contract snapshots (`auon.snapshot.json`)
  - `auon-analyzer` — Native Rust TS/TSX parser (`oxc_parser`), JSDoc contract parser, modular runtime plugins (`nextjs-app-router`, `go-http`, `elixir-phoenix`, `python-fastapi-django`, `php-laravel`, `generic-ts`), and overlay merger
  - `auon-model-checker` — Pure Rust SAT/domain model checker (`AUON001`–`AUON012`, `AUON101`–`AUON106`) and reusable expression evaluator
  - `auon-driver-proto` — Unified JSON-RPC 2.0 protocol (`auon-driver-v1`), `VerificationDriver` trait, and `StdioJsonRpcDriver`
  - `auon-driver-http` — Native Rust HTTP/1.1 API driver (`BACKEND_DEFECT`)
  - `auon-driver-runtime` — Passive runtime trace & invariant verifier (`ENVIRONMENT_DRIFT` vs `RUNTIME_BUG` + repro export)
  - `auon-engine` — Modular `EngineRegistry`, blame pipeline, coverage analysis, living docgen, SQLite history (`.auon/history.sqlite`), AI agent logs (`.auon/logs/`), CI reports, snapshots, and Workbench server
  - `auon-cli` — `auon` CLI binary (`discover`, `check`, `snapshot`, `verify`, `trace`, `workbench`, `docs`)
- `runtimes/` — Pluggable execution drivers & SDKs:
  - `runtimes/code-ui-driver/` — Deterministic Next.js/React bundler (`esbuild`), virtual shims, effect interception, headless logic/UI/API verifiers, auth plugins, and TypeScript-checked Workbench UI
  - `runtimes/browser-driver/` — Modular Playwright driver for Chromium, Firefox, and WebKit/Safari with live screencast, `@story` execution, and `@cleanup`
  - `runtimes/trace-sdk/` — Lightweight runtime trace SDK emitting `auon-driver-v1` JSONL events
  - `runtimes/examples/` — Reference external JSON-RPC driver (`mock-external-driver.mjs`)
- `skills/auon/` — Installable AI Agent Skill ([SKILL.md](skills/auon/SKILL.md) and [contract-syntax.md](skills/auon/references/contract-syntax.md))
- `docs/` — [Architecture](docs/ARCHITECTURE.md) and [Driver Protocol (`auon-driver-v1`)](docs/DRIVER_PROTOCOL.md)
- `playground/` — Self-contained sample projects and non-invasive contract overlays

---

## Documentation

- [Architecture Overview](docs/ARCHITECTURE.md)
- [Driver Protocol (`auon-driver-v1`) & SDK](docs/DRIVER_PROTOCOL.md)
- [Contract & CLI Reference](skills/auon/references/contract-syntax.md)

## Versioning & Releases

Auon follows [Conventional Commits](https://www.conventionalcommits.org/) and [Semantic Versioning](https://semver.org/). Releases are automated via [Release Please](https://github.com/googleapis/release-please):

- Pushing `fix:`, `feat:`, or `BREAKING CHANGE` commits to `main` automatically opens/updates a Release PR that bumps `Cargo.toml` (all workspace crates), `runtimes/*/package.json`, `version.txt`, and `CHANGELOG.md`.
- Merging the Release PR creates a `vX.Y.Z` Git tag, publishes the GitHub Release, and builds + attaches cross-platform `auon` CLI binaries (Linux, macOS, Windows) with SHA-256 checksums.

## License

Licensed under the [MIT License](LICENSE).
