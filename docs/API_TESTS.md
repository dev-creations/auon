# API Testing (`@http` & Live HTTP Driver)

Yanluo verifies your HTTP APIs at two levels:

1. **Static Contract & Route Drift Checking (`yanluo check`):** Cross-checks every `@http` contract against discovered routes and exported HTTP methods across all 6 backend ecosystems (`YANLUO011` / `YANLUO012`).
2. **Live HTTP Execution (`yanluo verify --driver http`):** Sends real HTTP/1.1 requests via the native Rust HTTP driver (`yanluo-driver-http`) and verifies status codes, response latency (`within`), required JSON fields, and body substrings — attributing failures strictly to `BACKEND_DEFECT`.

---

## 1. Zero-Annotation Discovery

Even before writing a single `@http` comment, `yanluo discover` scans your router files and maps every API endpoint, HTTP method, path parameter (`[id]`, `{id}`, `:id`, `<id>`), and auth middleware boundary:

```bash
yanluo discover ./my-api
```

Example output:
```text
Discovered API Routes (3):
  - /api/health [GET]
  - /api/tasks [GET,POST]
  - /api/tasks/{id} [DELETE]
```

---

## 2. Writing `@http` Contracts

Place `@http` directly above or inside your handler using your language's native comment syntax:

```text
@http <METHOD> <PATH> [within <DURATION>]
  <case_name>: status <CODE> [, body { ... } | form { ... }] [, fields { a, b }] [, contains "..."]
```

### Syntax Reference

| Clause | Required | Description | Example |
|---|---|---|---|
| `<METHOD>` | Yes | `GET`, `POST`, `PUT`, `PATCH`, `DELETE` | `POST` |
| `<PATH>` | Yes | Relative URL path (supports path params) | `/api/tasks` |
| `within <DURATION>` | No | Latency SLA (`ms` or `s`) | `within 500ms`, `within 2s` |
| `status <CODE>` | Yes | Exact expected HTTP status code | `status 201`, `status 400`, `status 401` |
| `body { ... }` | No | JSON request body (`Content-Type: application/json`) | `body { "title": "Ship docs" }` |
| `form { ... }` | No | Form-encoded request body (`application/x-www-form-urlencoded`) | `form { email: "a@b.com" }` |
| `fields { ... }` | No | Top-level JSON keys that **must** exist in the response | `fields { id, title }` |
| `contains "..."` | No | Substring that must appear in the response body | `contains "ok"` |

### Multiple Cases in One Contract

Test happy paths, validation errors, and unauthorized access together:

```rust
/// @http POST /api/tasks within 2s
///   created:      status 201, body { "title": "Write docs" }, fields { id, title }
///   empty_title:  status 400, body { "title": "" }, fields { error }, contains "required"
pub async fn create_task(Json(payload): Json<CreateTaskInput>) -> impl IntoResponse { ... }
```

In Python (either `#` comments or docstrings):
```python
@app.get("/api/health")
async def health():
    """
    @http GET /api/health within 1s
      ok: status 200, fields { status }, contains "ok"
    """
    return {"status": "ok"}
```

In Go:
```go
// @http GET /api/health within 1s
//   ok: status 200, fields { status }, contains "ok"
func HandleHealth(w http.ResponseWriter, r *http.Request) { ... }
```

---

## 3. Running API Tests

### Static Route & Method Drift Check (No Server Required)

```bash
yanluo check ./my-api
```

If an `@http` contract points to a deleted route or an unsupported HTTP verb (for example `@http PUT /api/health` when only `GET` exists), `yanluo check` immediately fails with `YANLUO011`:
- Missing route -> `SPEC_DEFECT`
- Route exists, method missing -> `BACKEND_DEFECT`

### Live HTTP Verification

Start your backend server (Express, Laravel, Phoenix, FastAPI, Axum, Go, or Next.js), then run:

```bash
yanluo verify ./my-api --driver http --base-url http://localhost:8080
```

For machine-readable CI output:
```bash
yanluo verify ./my-api --driver http --base-url http://localhost:8080 \
  --ci --junit yanluo-api-junit.xml --json-report yanluo-api.json
```

---

## 4. `live_http` vs `in_process` Mode

In `yanluo.config.json`, the `http-api` engine supports two modes:

| Mode | Supported Runtimes | How It Runs |
|---|---|---|
| `"live_http"` | **All platforms** (Node.js, PHP, Elixir, Python, Rust, Go, Next.js) | Sends real HTTP requests to `base_url` via `yanluo-driver-http`. |
| `"in_process"` | Next.js App Router (`app/api/**/route.ts`) | Imports and invokes exported `GET`/`POST` handlers directly inside the Code-UI sandbox without starting a dev server. |

```json
{
  "schema_version": 2,
  "plugins": {
    "engines": [
      {
        "id": "http-api",
        "name": "HTTP / API Engine",
        "kind": "http-api",
        "enabled": true,
        "mode": "live_http",
        "base_url": "http://localhost:8080"
      }
    ]
  }
}
```

---

## 5. Authentication & Accounts

To test protected endpoints without hardcoding secrets, configure `plugins.auth` and `accounts` in `yanluo.config.json` and store credentials in `.env`:

```json
{
  "plugins": {
    "auth": {
      "plugin": "bearer-token",
      "enabled": true,
      "base_url": "http://localhost:8080",
      "sign_in_path": "/api/auth/login",
      "session_path": "/api/auth/me",
      "sign_out_path": "/api/auth/logout"
    }
  },
  "accounts": [
    { "id": "guest", "label": "Guest", "role": "guest", "auth": "none" },
    {
      "id": "admin",
      "label": "Admin",
      "role": "admin",
      "auth": "env",
      "email_env": "YANLUO_ADMIN_EMAIL",
      "password_env": "YANLUO_ADMIN_PASSWORD",
      "token_env": "YANLUO_ADMIN_TOKEN"
    }
  ]
}
```

Supported auth plugins:
- `"cookie-login"` — Generic email/password `POST` login (`sign_in_path`, e.g. `/api/v1/auth/login` or `/api/auth/sign-in/email`) that captures `Set-Cookie` headers and optionally checks `session_path` (works with Go, Express, Laravel, Django, Better Auth, etc.; `"better-auth"` remains supported as an alias).
- `"bearer-token"` — `Authorization: Bearer <token>` header from `token_env` or sign-in JSON token response.
- `"custom-cookie"` — Generic form/JSON login endpoint issuing `Set-Cookie` sessions (works with Laravel Sanctum/Session, Phoenix, Django, Express, Go, Axum).

---

## 6. Interactive API Exploration in Workbench

Run `yanluo workbench ./my-api --port 4173` to inspect all discovered API routes, view extracted path/query/body schemas, switch between `guest` and authenticated accounts, send live requests, and view timing + response payloads side-by-side.
