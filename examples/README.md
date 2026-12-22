# Yanluo Multi-Language Examples

Lightweight, dependency-free reference sketches showing how **Yanluo** works natively across **Node.js**, **PHP**, **Elixir**, **Python**, **Rust**, and **Go**.

Every example models the same minimal **Task Board** app (`/tasks`, `/api/health`, `/api/tasks`, `/api/tasks/:id`) using only **native language comments** — with `@story` blocks placed **directly at the end inside the page/controller/LiveView function** (no separate story file and no manual `@target` needed).

## Supported Platforms & Comment Styles

| Directory | Platform & Auto-Detection | Runtime Adapter ID | Native Comment Styles | End-of-Function `@story` Binding |
|---|---|---|---|---|
| [nodejs/](nodejs/src/server.mjs) | Node.js (Express / Fastify / Hono / Koa / `node:http`) | `nodejs` | `//`, `/** ... */`, `/* ... */` | `app.get("/tasks", tasksPage)` or inline callback |
| [php/](php/app/Http/Controllers/TaskController.php) | PHP (Laravel / Symfony / Slim) | `php-laravel` | `/** ... */`, `//`, `#` (`#[Attr]` ignored) | `routes/web.php` controller binding or `#[Route]` |
| [elixir/](elixir/lib/demo_web/live/tasks_live.ex) | Elixir (Phoenix / LiveView) | `elixir-phoenix` | `#`, `@doc """..."""` | `router.ex` `live "/tasks", TasksLive` / controller |
| [python/](python/app/main.py) | Python (FastAPI / Django / Flask) | `python-fastapi-django` | `#`, `"""..."""`, `'''...'''` | `@app.get("/tasks")` decorator or `urls.py` |
| [rust/](rust/src/main.rs) | Rust (Axum / Actix-Web / Rocket / Warp / Poem) | `rust-web` | `///`, `//!`, `//`, `/* ... */` | `.route("/tasks", get(tasks_page))` or `#[get("/tasks")]` |
| [go/](go/handlers.go) | Go (`net/http` / Chi / Gin / Echo / Fiber) | `go-http` | `//`, `/* ... */` | `mux.HandleFunc("GET /tasks", HandleTasksPage)` |

> For full Next.js App Router + React UI sandbox verification (`@ui.action`, `@effect`, Server Actions), see [`playground/nextjs-register/`](../playground/nextjs-register/).

## Try Any Example Immediately

No `npm install`, `composer install`, `pip install`, or `mix deps.get` is required to run static discovery, formal model checking, or Living Docs generation:

```bash
# Discover routes, pages, @http contracts, @state invariants, and in-function @stories
cargo run -p yanluo-cli -- discover ./examples/nodejs
cargo run -p yanluo-cli -- discover ./examples/php
cargo run -p yanluo-cli -- discover ./examples/elixir
cargo run -p yanluo-cli -- discover ./examples/python
cargo run -p yanluo-cli -- discover ./examples/rust
cargo run -p yanluo-cli -- discover ./examples/go

# Run static contract verification + SAT invariant checking
cargo run -p yanluo-cli -- check ./examples/rust

# Generate Living Documentation (Markdown)
cargo run -p yanluo-cli -- docs ./examples/python --format md --out /tmp/python-docs.md

# Execute live API + Browser E2E tests against a running server
cargo run -p yanluo-cli -- verify ./examples/go --driver http --base-url http://localhost:8080
cargo run -p yanluo-cli -- verify ./examples/go --driver browser --base-url http://localhost:8080
```

See [`docs/PLATFORMS.md`](../docs/PLATFORMS.md) for detailed setup instructions per ecosystem.
