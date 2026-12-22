"""Yanluo Python (FastAPI) Example — Native Comments & End-of-Function @story."""

from fastapi import FastAPI, HTTPException, Response
from fastapi.responses import HTMLResponse
from pydantic import BaseModel

app = FastAPI()

# @state TaskWorkflow
# @always status == "done" => title != ""
# @always status == "archived" => title != ""
TASKS: list[dict[str, str]] = []


class CreateTaskInput(BaseModel):
    title: str


@app.get("/tasks", response_class=HTMLResponse)
async def tasks_page() -> str:
    return """
    <main>
      <h1 data-testid="tasks-heading">Tasks</h1>
      <form method="post" action="/api/tasks">
        <input data-testid="task-title" name="title" />
        <button type="submit">Add Task</button>
      </form>
    </main>
    """
    # @story Create and clean up a task in Python
    # @feature Tasks
    # @step expect visible "tasks-heading"
    # @step fill "task-title" = "Ship {{run_id}}"
    # @step submit
    # @step expect api POST /api/tasks -> 201 save taskId = response.id
    # @step expect text "Ship {{run_id}}"
    # @cleanup api DELETE /api/tasks/{{taskId}} -> 204


@app.get("/api/health")
async def health() -> dict[str, str]:
    """
    @http GET /api/health within 1s
      ok: status 200, fields { status }, contains "ok"
    """
    return {"status": "ok"}


@app.get("/api/tasks")
async def list_tasks() -> dict[str, list[dict[str, str]]]:
    return {"tasks": TASKS}


# @http POST /api/tasks within 2s
#   created:     status 201, body { "title": "Write docs" }, fields { id, title }
#   empty_title: status 400, body { "title": "" }, fields { error }
@app.post("/api/tasks", status_code=201)
async def create_task(payload: CreateTaskInput) -> dict[str, str]:
    title = payload.title.strip()
    if not title:
        raise HTTPException(status_code=400, detail={"error": "title is required"})
    task = {"id": f"task_{len(TASKS) + 1}", "title": title, "status": "open"}
    TASKS.append(task)
    return task


@app.delete("/api/tasks/{task_id}", status_code=204)
async def delete_task(task_id: str) -> Response:
    TASKS[:] = [t for t in TASKS if t["id"] != task_id]
    return Response(status_code=204)
