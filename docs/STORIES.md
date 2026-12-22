# User Stories (`@story`) & Automatic `@cleanup`

User stories in Yanluo describe real end-to-end user journeys — written directly inside your application code using **native language comments**, executed in real browsers, and rendered into living product documentation.

---

## 1. End-of-Function Stories (Recommended Pattern)

Instead of maintaining fragile E2E specs in a separate `e2e/` folder that drifts out of sync with your code, place `@story` **directly at the end inside the function** that renders the page or mounts the view.

Yanluo detects the enclosing function span, automatically resolves its URL route from your router/decorator, and binds the story to that route — **no extra file and no `@target` tag needed**.

### Examples Across Languages

**Rust (Axum):**
```rust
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

**Python (FastAPI):**
```python
@app.get("/tasks", response_class=HTMLResponse)
async def tasks_page() -> str:
    return '<h1 data-testid="tasks-heading">Tasks</h1>...'
    # @story Create and clean up a task
    # @feature Tasks
    # @step expect visible "tasks-heading"
    # @step fill "task-title" = "Ship {{run_id}}"
    # @step submit
    # @step expect api POST /api/tasks -> 201 save taskId = response.id
    # @step expect text "Ship {{run_id}}"
    # @cleanup api DELETE /api/tasks/{{taskId}} -> 204
```

**Elixir (Phoenix LiveView):**
```elixir
def mount(_params, _session, socket) do
  {:ok, assign(socket, tasks: [])}

  # @story Create and clean up a task
  # @feature Tasks
  # @step expect visible "tasks-heading"
  # @step fill "task-title" = "Ship {{run_id}}"
  # @step submit
  # @step expect api POST /api/tasks -> 201 save taskId = response.id
  # @step expect text "Ship {{run_id}}"
  # @cleanup api DELETE /api/tasks/{{taskId}} -> 204
end
```

**PHP (Laravel):**
```php
public function index()
{
    return view('tasks.index');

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

**Go (`net/http`):**
```go
func HandleTasksPage(w http.ResponseWriter, r *http.Request) {
    _, _ = w.Write([]byte(`<h1 data-testid="tasks-heading">Tasks</h1>...`))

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

**Node.js / Next.js:**
```tsx
export default async function TasksPage() {
  return <TasksView />;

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

> Classic leading doc comments above the function (e.g. `/** @story ... */` on `export default function Page()`) also remain 100% supported, and you can still write `@target /custom/path` explicitly whenever you want to override the inferred starting URL.

---

## 2. Story Header Tags

| Tag | Required | Description | Example |
|---|---|---|---|
| `@story <title>` | Yes | Human-readable title (auto-generates a stable slug ID like `story_create_and_clean_up_a_task`) | `@story Create and clean up a task` |
| `@feature <group>` | No | Groups stories in Workbench & `yanluo docs` (auto-inferred from route if omitted) | `@feature Tasks` |
| `@as <role>` | No | Account role (`guest`, `user`, `admin`, or any account ID in `yanluo.config.json`) | `@as admin` |
| `@target <route>` | No | Starting URL (auto-inferred from enclosing function when omitted!) | `@target /tasks` |

---

## 3. Step Actions (`@step`)

Selectors (`<target>`) automatically resolve in order: `[data-testid="<target>"]`, CSS selector (`#id`, `.cls`, `[attr]`), ARIA label / placeholder, or visible button/link text.

| Step | What It Does |
|---|---|
| `@step goto "/tasks"` | Navigates the browser to a route (supports `{{var}}`). |
| `@step locale "de"` | Switches the locale path prefix (`/en/...` -> `/de/...`). |
| `@step fill "<target>" = "<value>"` | Clears and fills an `<input>` or `<textarea>` (supports `{{run_id}}`, `{{var}}`). |
| `@step select "<target>" = "<value>"` | Selects an option by value or label in a `<select>`. |
| `@step click "<target>"` | Clicks a button, link, or element and waits for navigation/network settlement. |
| `@step check "<target>"` / `uncheck "<target>"` | Checks or unchecks a checkbox. |
| `@step submit` | Clicks the first `button[type="submit"]` and waits for network/DOM settlement. |
| `@step wait 300ms` | Explicit wait (capped at 3000ms). |
| `@step choose <effect> -> <outcome>` | Deterministic branch selection inside Code-UI sandbox runs. |

---

## 4. Step Assertions (`@step expect ...`)

| Assertion | What It Verifies |
|---|---|
| `@step expect visible "<target>"` | Element is attached and visible in viewport/DOM. |
| `@step expect !visible "<target>"` | Element is hidden or removed from DOM. |
| `@step expect text "<substring>"` | Visible page text contains `<substring>` (supports `{{var}}`). |
| `@step expect !text "<substring>"` | Visible page text does NOT contain `<substring>`. |
| `@step expect disabled "<target>"` | Button/input is disabled. |
| `@step expect enabled "<target>"` | Button/input is enabled. |
| `@step expect route "/tasks"` | Current URL pathname matches `/tasks`. |
| `@step expect route "/tasks/:taskId"` | Matches pattern AND captures `:taskId` (or `{taskId}`) into `{{taskId}}`. |
| `@step expect not_found` | Page returned HTTP 404 or renders a Not Found view. |
| `@step expect api POST /api/tasks -> 201` | Verifies a real browser network call returned status `201`. |
| `@step expect api POST /api/tasks -> 201 save taskId = response.id` | Verifies the network call AND captures nested JSON field `response.id` into `{{taskId}}`. |

---

## 5. Template Variables & Capturing IDs

Use built-in and captured variables so parallel runs never collide on unique database constraints:

- `{{run_id}}` — Unique short alphanumeric token per story execution (e.g. `k7m2p9`).
- `{{timestamp}}` — Current epoch milliseconds.
- `{{myVar}}` — Captured earlier via either:
  1. **JSON Response Capture:** `@step expect api POST /api/tasks -> 201 save taskId = response.id` (supports nested paths like `response.data.task.id`).
  2. **URL Route Capture:** `@step expect route "/tasks/:taskId"` (ideal for server-side redirects and Server Actions).

---

## 6. Guaranteed `@cleanup` (`try / finally`)

Every mutating story should clean up the records it creates. Yanluo executes `@cleanup` inside a guaranteed `try / finally` block using the **same authenticated browser context** — even if an assertion fails mid-story.

### API Cleanup (Fastest & Recommended)

```text
@cleanup api DELETE /api/tasks/{{taskId}}
@cleanup api DELETE /api/tasks/{{taskId}} -> 204
@cleanup api POST /api/tasks/archive { "id": "{{taskId}}" } -> 200
```

- Without `-> <status>`, any `2xx` status passes.
- If the story failed *before* `taskId` was captured, Yanluo automatically skips cleanup steps referencing unresolved `{{taskId}}` instead of firing malformed requests.

### UI Cleanup (When No Delete API Exists)

Any `@step` command also works as a `@cleanup` command:

```text
@cleanup goto "/tasks"
@cleanup click "delete-task-{{taskId}}"
@cleanup expect !visible "task-row-{{taskId}}"
```

---

## 7. Multiple Stories in One Function or File

You can place multiple `@story` blocks in the same function or file (separated by a blank line or separate comment blocks), for example a happy-path story and a validation-error story — Yanluo extracts and runs all of them independently.
