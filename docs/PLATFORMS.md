# Supported Platforms & Native Comments

Yanluo works across **PHP, Elixir, Node.js, Python, Rust, Go**, and **TypeScript / Next.js** using each language's **native comment syntax** — no special preprocessors, no custom file extensions, and no detached test files required.

Every `@story` can live **directly at the end inside the function** that handles the page, controller action, or LiveView, and Yanluo automatically resolves its target route from your framework's router or decorators.

---

## Platform Matrix

| Language / Ecosystem | Auto-Detected Frameworks | Adapter ID (`yanluo.config.json`) | Native Comment Syntax | Route Auto-Resolution for In-Function `@story` |
|---|---|---|---|---|
| **Node.js** | Express, Fastify, Hono, Koa, Elysia, NestJS, `node:http` | `nodejs` | `//`, `/** ... */`, `/* ... */` | `app.get("/tasks", handler)` or inline callback `app.get("/tasks", (req, res) => { ... })` |
| **PHP** | Laravel (`artisan`, `routes/*.php`), Symfony (`#[Route]`), Slim | `php-laravel` | `/** ... */`, `//`, `#` (PHP 8 `#[Attr]` ignored) | `routes/web.php` (`[TaskController::class, 'index']`, `'TaskController@index'`) or `#[Route('/tasks')]` |
| **Elixir** | Phoenix, Phoenix LiveView (incl. Umbrella `apps/*`) | `elixir-phoenix` | `#`, `@doc """..."""` | `router.ex` (`live "/tasks", TasksLive`, `get "/tasks", Controller, :index`, `resources`) |
| **Python** | FastAPI, Django (`urls.py`), Flask | `python-fastapi-django` | `#`, `"""..."""`, `'''...'''` | `@app.get("/tasks")`, `@router.get(...)` (+ `APIRouter(prefix=...)`), `@app.route(...)`, or Django `urls.py` |
| **Rust** | Axum, Actix-Web, Rocket, Warp, Poem, Salvo, Tide, `tiny_http` | `rust-web` | `///`, `//!`, `//`, `/* ... */` | `.route("/tasks", get(tasks_page))` or `#[get("/tasks")]` / `#[route("/tasks")]` |
| **Go** | `net/http` (Go 1.22+ `ServeMux`), Chi, Gin, Echo, Fiber | `go-http` | `//`, `/* ... */` | `mux.HandleFunc("GET /tasks", HandleTasksPage)`, `r.GET("/tasks", ...)`, or inline `func(...)` |
| **TypeScript / Next.js** | Next.js App Router, generic TS/React | `nextjs-app-router` / `generic-ts` | `/** ... */`, `//`, `/* ... */` | File-system route (`app/**/page.tsx`, route groups `(group)` stripped) |

---

## How Native Comment Extraction Works

1. **String-Literal-Aware Scanning:** Yanluo tokenizes each language's strings accurately — including Rust raw strings (`r#"..."#`) and lifetimes (`'a`), Go raw backtick strings, PHP 8 attributes (`#[Route(...)]`), and Python/Elixir triple-quoted docstrings — so URLs (`https://...`) or `#` / `/*` inside strings never trigger false matches.
2. **Consecutive Line Comment Grouping:** Contiguous `//`, `///`, or `#` lines are automatically grouped into a single contract block, preserving relative indentation for indented `@http` cases.
3. **Both Leading & Trailing (In-Function) Placement:**
   - **Leading comments** above a struct/class/function are great for `@state`, `@always`, and `@http`.
   - **Trailing comments at the end inside a function** are ideal for `@story` — keeping the code clean at the top while co-locating the executable E2E story inside the exact function that renders the route.
4. **Automatic Route Inference:** When `@story` omits `@target`, Yanluo locates the innermost enclosing function span (brace-scoped for Node.js/PHP/Rust/Go, indentation-scoped for Python, `do ... end`-scoped for Elixir), resolves its route from the framework's router or decorator, and sets `target` automatically.

---

## Side-by-Side Examples

All 6 runnable reference sketches are available in [`examples/`](../examples/README.md).

### Node.js (Express / Fastify / Hono)

```js
// examples/nodejs/src/server.mjs

// @state TaskWorkflow
// @always status == "done" => title != ""

/**
 * @http POST /api/tasks within 2s
 *   created:     status 201, body { "title": "Write docs" }, fields { id, title }
 *   empty_title: status 400, body { "title": "" }, fields { error }
 */
export function createTaskHandler(req, res) { /* ... */ }

export function tasksPageHandler(_req, res) {
  res.type("html").send(`<h1 data-testid="tasks-heading">Tasks</h1>...`);

  // @story Create and clean up a task in Node.js
  // @feature Tasks
  // @step expect visible "tasks-heading"
  // @step fill "task-title" = "Ship {{run_id}}"
  // @step submit
  // @step expect api POST /api/tasks -> 201 save taskId = response.id
  // @step expect text "Ship {{run_id}}"
  // @cleanup api DELETE /api/tasks/{{taskId}} -> 204
}

app.get("/tasks", tasksPageHandler);
app.post("/api/tasks", createTaskHandler);
```

### PHP (Laravel / Symfony / Slim)

```php
// examples/php/app/Http/Controllers/TaskController.php

/**
 * @state TaskWorkflow
 * @always status == "done" => title != ""
 */
class TaskController
{
    public function index() // bound in routes/web.php: Route::get('/tasks', [TaskController::class, 'index']);
    {
        return view('tasks.index');

        // @story Create and clean up a task in PHP
        // @feature Tasks
        // @step expect visible "tasks-heading"
        // @step fill "task-title" = "Ship {{run_id}}"
        // @step submit
        // @step expect api POST /api/tasks -> 201 save taskId = response.id
        // @step expect text "Ship {{run_id}}"
        // @cleanup api DELETE /api/tasks/{{taskId}} -> 204
    }

    /**
     * @http POST /api/tasks within 2s
     *   created:     status 201, body { "title": "Write docs" }, fields { id, title }
     *   empty_title: status 400, body { "title": "" }, fields { error }
     */
    public function store(Request $request) { /* ... */ }
}
```

### Elixir (Phoenix / LiveView)

```elixir
# examples/elixir/lib/demo_web/live/tasks_live.ex
defmodule DemoWeb.TasksLive do
  use DemoWeb, :live_view

  # Bound in router.ex: live "/tasks", TasksLive, :index
  def mount(_params, _session, socket) do
    {:ok, assign(socket, tasks: [])}

    # @story Create and clean up a task in Elixir LiveView
    # @feature Tasks
    # @step expect visible "tasks-heading"
    # @step fill "task-title" = "Ship {{run_id}}"
    # @step submit
    # @step expect api POST /api/tasks -> 201 save taskId = response.id
    # @step expect text "Ship {{run_id}}"
    # @cleanup api DELETE /api/tasks/{{taskId}} -> 204
  end
end
```

```elixir
# examples/elixir/lib/demo_web/controllers/task_controller.ex
defmodule DemoWeb.TaskController do
  # @state TaskWorkflow
  # @always status == "done" => title != ""

  @doc """
  @http GET /api/health within 1s
    ok: status 200, fields { status }, contains "ok"
  """
  def health(conn, _params), do: json(conn, %{status: "ok"})
end
```

### Python (FastAPI / Django / Flask)

```python
# examples/python/app/main.py

# @state TaskWorkflow
# @always status == "done" => title != ""

@app.get("/tasks", response_class=HTMLResponse)
async def tasks_page() -> str:
    return '<h1 data-testid="tasks-heading">Tasks</h1>...'
    # @story Create and clean up a task in Python
    # @feature Tasks
    # @step expect visible "tasks-heading"
    # @step fill "task-title" = "Ship {{run_id}}"
    # @step submit
    # @step expect api POST /api/tasks -> 201 save taskId = response.id
    # @step expect text "Ship {{run_id}}"
    # @cleanup api DELETE /api/tasks/{{taskId}} -> 204

@app.get("/api/health")
async def health():
    """
    @http GET /api/health within 1s
      ok: status 200, fields { status }, contains "ok"
    """
    return {"status": "ok"}
```

### Rust (Axum / Actix-Web / Rocket)

```rust
// examples/rust/src/main.rs

/// @state TaskWorkflow
/// @always status == "done" => title != ""
pub struct Task { pub id: String, pub title: String, pub status: String }

pub async fn tasks_page() -> Html<&'static str> {
    Html(r#"<h1 data-testid="tasks-heading">Tasks</h1>..."#)

    // @story Create and clean up a task in Rust
    // @feature Tasks
    // @step expect visible "tasks-heading"
    // @step fill "task-title" = "Ship {{run_id}}"
    // @step submit
    // @step expect api POST /api/tasks -> 201 save taskId = response.id
    // @step expect text "Ship {{run_id}}"
    // @cleanup api DELETE /api/tasks/{{taskId}} -> 204
}

/// @http GET /api/health within 1s
///   ok: status 200, fields { status }, contains "ok"
pub async fn health() -> Json<serde_json::Value> { /* ... */ }
```

### Go (`net/http` / Chi / Gin / Echo / Fiber)

```go
// examples/go/handlers.go (routes registered in main.go via mux.HandleFunc("GET /tasks", HandleTasksPage))

// @state TaskWorkflow
// @always status == "done" => title != ""
type Task struct { ID, Title, Status string }

func HandleTasksPage(w http.ResponseWriter, r *http.Request) {
    _, _ = w.Write([]byte(`<h1 data-testid="tasks-heading">Tasks</h1>...`))

    // @story Create and clean up a task in Go
    // @feature Tasks
    // @step expect visible "tasks-heading"
    // @step fill "task-title" = "Ship {{run_id}}"
    // @step submit
    // @step expect api POST /api/tasks -> 201 save taskId = response.id
    // @step expect text "Ship {{run_id}}"
    // @cleanup api DELETE /api/tasks/{{taskId}} -> 204
}

// @http GET /api/health within 1s
//   ok: status 200, fields { status }, contains "ok"
func HandleHealth(w http.ResponseWriter, r *http.Request) { /* ... */ }
```

---

## Overriding the Runtime Adapter

By default (`"adapter": "auto"`), Yanluo auto-detects your stack from manifest files (`Cargo.toml`, `go.mod`, `mix.exs`, `composer.json`, `pyproject.toml`, `package.json`). In polyglot monorepos you can pin a specific adapter in `yanluo.config.json`:

```json
{
  "schema_version": 2,
  "plugins": {
    "runtime": {
      "adapter": "rust-web",
      "modules": {
        "rust.http_routes": true,
        "rust.auth_guards": true,
        "rust.native_comments": true
      }
    }
  }
}
```

Valid `adapter` values: `"auto"`, `"nextjs-app-router"`, `"nodejs"`, `"php-laravel"`, `"elixir-phoenix"`, `"python-fastapi-django"`, `"rust-web"`, `"go-http"`, `"generic-ts"`.
