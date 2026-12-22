# Yanluo Contract & CLI Reference

## 1. Story Steps (`@step`)

Every `@story` block requires a title, optional `@feature <Group>`, optional `@as guest|user|admin`, optional `@target` (omitted when placed inside or above a page/controller/LiveView/handler function in Node.js, Next.js, PHP, Elixir, Python, Rust, or Go), at least one `@step`, and optional `@cleanup` lines. Use native comments (`//`, `///`, `/* */`, `/** */`, `#`, `"""..."""`, `@doc """..."""`).

### Actions
- `@step goto "/en/dashboard"` — Navigate browser to route (supports `{{var}}`).
- `@step locale "de"` — Switch locale prefix (`/en/...` -> `/de/...`).
- `@step fill "<target>" = "<value>"` — Fill input/textarea (`<target>` matches `data-testid`, `#id`, CSS selector, ARIA label, or placeholder).
- `@step select "<target>" = "<value>"` — Select option on `<select>`.
- `@step click "<target>"` — Click button/link/element (`data-testid`, CSS, ARIA role+name, or text). Automatically waits for Next.js navigation or Server Action network settlement.
- `@step check "<target>"` / `@step uncheck "<target>"` — Toggle checkbox.
- `@step submit` — Click first `button[type="submit"]` and wait for network/DOM settlement.
- `@step wait 300ms` — Wait up to 3000ms.
- `@step choose <effect> -> <outcome>` — Sandbox-only deterministic branch selection.

### Assertions (`@step expect ...`)
- `@step expect visible "<target>"` / `@step expect !visible "<target>"`
- `@step expect text "<substring>"` / `@step expect !text "<substring>"`
- `@step expect disabled "<target>"` / `@step expect enabled "<target>"`
- `@step expect route "/en/decks"` — Exact/suffix route check.
- `@step expect route "/en/decks/:deckId"` — Route pattern match + **auto-captures** `deckId` into `{{deckId}}`. (Also supports `{deckId}`.)
- `@step expect not_found` — Expects HTTP 404 or Not Found page.
- `@step expect api POST /api/decks -> 201` — Verifies real browser network request & status.
- `@step expect api POST /api/decks -> 201 save deckId = response.deck.id` — Verifies request & **captures JSON field** into `{{deckId}}`.

### Automatic Cleanup (`@cleanup`)
Always executed inside `try / finally` using the same authenticated browser context:
- `@cleanup api DELETE /api/decks/{{deckId}}` (expects `2xx`)
- `@cleanup api DELETE /api/decks/{{deckId}} -> 204` (expects exact status)
- `@cleanup api POST /api/decks/cleanup { "id": "{{deckId}}" } -> 200` (with JSON body)
- `@cleanup <any @step command>` — e.g. `@cleanup goto "/en/decks"`, `@cleanup click "deck-delete-{{deckId}}"`, `@cleanup expect !visible "deck-row-{{deckId}}"`.

### Template Variables
- `{{run_id}}` — Unique random alphanumeric run token (safe for DB names/slugs).
- `{{timestamp}}` — Epoch milliseconds.
- `{{<capturedVar>}}` — Captured via `expect route ".../:var"` or `expect api ... save var = response.path`.

---

## 2. Business Logic Contracts (`@case`)

Place directly above exported pure TypeScript functions:
- `@case <name>: (<arg1>, <arg2>) => <expectedJson>`
- `@case <name>: (<arg1>) => throws "<substring>"`

Arguments and expected values use standard JSON syntax.

---

## 3. UI Action & Effect Contracts (`@ui.action`, `@effect`, `@returns.async`)

```ts
/**
 * @effect POST /api/newsletter
 * @returns.async within 2s
 *   ok:            { subscribed }
 *   invalid_email: { error }
 *   network_error
 */
```

```tsx
/**
 * @ui.action submit -> POST /api/newsletter
 *   ok:            show success
 *   invalid_email: show error(error), !POST /api/newsletter
 *   network_error: show error
 */
```

Supported `@ui.action` branch effects:
- `route "/path"`
- `show <slot>` / `show <slot>(<field>)` / `hide <slot>`
- `show text("<substring>")`
- `call <effect>` / `!<effect>`

---

## 4. HTTP Contracts (`@http`)

```ts
/**
 * @http POST /api/newsletter within 2s
 *   invalid: status 400, body { "email": "bad" }, fields { error }, contains "invalid"
 *   ok:      status 200, form { email: "a@b.com" }, fields { ok }
 */
```

---

## 5. System State Invariants (`@state`, `@always`, `@eventually`, `@assumes`)

```ts
/**
 * @state Session
 * @always route == "/dashboard" => user != null
 * @eventually submitting => within 5s !submitting
 * @assumes auth.latency_ms < 2000
 */
```

---

## 6. CLI Commands

| Command | Purpose |
|---|---|
| `yanluo discover <dir> [--json]` | Discover pages, API routes, components, contracts without annotations |
| `yanluo check <dir> [--snapshot] [--overlay <f>] [--json]` | Static OXC + formal model check |
| `yanluo snapshot <dir> [--update]` | Create or diff `yanluo.snapshot.json` |
| `yanluo verify <dir> --driver <code-ui\|http\|browser\|external\|all> [--base-url <url>] [--only-route <r>] [--only-story <id>] [--ci] [--junit <path>] [--summary <path>] [--json-report <path>] [--json]` | Execute verification pipeline |
| `yanluo docs <dir> [--format md\|html] [--out <path>]` | Generate living verified product documentation (hydrates `.yanluo/history.sqlite`) |
| `yanluo trace <dir> --input <file.jsonl> [--export-repro <path>] [--json]` | Verify runtime JSONL traces (`ENVIRONMENT_DRIFT` vs `RUNTIME_BUG`) |
| `yanluo workbench <dir> [--port 4173]` | Launch interactive Yanluo Workbench UI |

---

## 7. `yanluo.config.json` Schema (v2 Summary)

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
      { "id": "http-api", "name": "HTTP / API Engine", "kind": "http-api", "enabled": true, "mode": "live_http", "base_url": "http://localhost:3000", "exclude_routes": [] },
      { "id": "browser-e2e", "name": "Browser Engine (Playwright)", "kind": "browser", "enabled": true, "mode": "headless", "browsers": ["chromium"], "base_url": "http://localhost:3000", "scope": "all_pages", "include_stories": true, "concurrency": 4, "exclude_routes": ["/auth/google", "/r/:token/pdf"] }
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
    { "id": "admin", "label": "Admin", "role": "admin", "auth": "env", "email_env": "YANLUO_ADMIN_EMAIL", "password_env": "YANLUO_ADMIN_PASSWORD" },
    { "id": "api_user", "label": "API Key User", "role": "user", "auth": "token_env", "token_env": "API_KEY", "include_routes": ["/api/v1/*"], "exclude_routes": ["/api/v1/openapi.json"] }
  ]
}
```

- `exclude_routes` (alias `ignore_routes`) on `browser-e2e` / `http-api` skips matching routes during automatic sweeps (supports `:param`, `[param]`, `{param}`, `*`, and `**`).
- `include_routes` and `exclude_routes` on an account scope which protected routes that account is tested against (ideal when customer APIs and internal APIs use separate credentials).
- Supported `plugins.runtime.adapter` values: `"auto"` | `"nextjs-app-router"` | `"nodejs"` | `"php-laravel"` | `"elixir-phoenix"` | `"python-fastapi-django"` | `"rust-web"` | `"go-http"` | `"generic-ts"`.
- Supported `browsers` values: `"chromium"` | `"firefox"` | `"webkit"` (Safari).
