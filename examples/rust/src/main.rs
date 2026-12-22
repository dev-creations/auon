//! Yanluo Rust (Axum) Example — Native Comments & End-of-Function `@story`.

use axum::{
    extract::Path,
    http::StatusCode,
    response::Html,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};

/// @state TaskWorkflow
/// @always status == "done" => title != ""
/// @always status == "archived" => title != ""
#[derive(Debug, Serialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateTaskInput {
    pub title: String,
}

pub fn app() -> Router {
    Router::new()
        .route("/tasks", get(tasks_page))
        .route("/api/health", get(health))
        .route("/api/tasks", get(list_tasks).post(create_task))
        .route("/api/tasks/{id}", delete(delete_task))
}

pub async fn tasks_page() -> Html<&'static str> {
    Html(
        r#"
        <main>
          <h1 data-testid="tasks-heading">Tasks</h1>
          <form method="post" action="/api/tasks">
            <input data-testid="task-title" name="title" />
            <button type="submit">Add Task</button>
          </form>
        </main>
        "#,
    )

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
pub async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

pub async fn list_tasks() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "tasks": [] }))
}

/// @http POST /api/tasks within 2s
///   created:     status 201, body { "title": "Write docs" }, fields { id, title }
///   empty_title: status 400, body { "title": "" }, fields { error }
pub async fn create_task(
    Json(payload): Json<CreateTaskInput>,
) -> (StatusCode, Json<serde_json::Value>) {
    let title = payload.title.trim();
    if title.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "title is required" })),
        );
    }
    (
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": "task_1", "title": title, "status": "open" })),
    )
}

pub async fn delete_task(Path(_id): Path<String>) -> StatusCode {
    StatusCode::NO_CONTENT
}

#[tokio::main]
async fn main() {
    let _router = app();
}
