// Yanluo Node.js (Express) Example — Native Comments & End-of-Function @story
import express from "express";

const app = express();
app.use(express.json());

// @state TaskWorkflow
// @always status == "done" => title != ""
// @always status == "archived" => title != ""
const tasks = [];

/**
 * @http GET /api/health within 1s
 *   ok: status 200, fields { status }, contains "ok"
 */
export function healthHandler(_req, res) {
  res.json({ status: "ok" });
}

export function listTasksHandler(_req, res) {
  res.json({ tasks });
}

/**
 * @http POST /api/tasks within 2s
 *   created:     status 201, body { "title": "Write docs" }, fields { id, title }
 *   empty_title: status 400, body { "title": "" }, fields { error }
 */
export function createTaskHandler(req, res) {
  const title = String(req.body?.title ?? "").trim();
  if (!title) {
    return res.status(400).json({ error: "title is required" });
  }
  const task = { id: `task_${Date.now()}`, title, status: "open" };
  tasks.push(task);
  return res.status(201).json(task);
}

export function deleteTaskHandler(req, res) {
  const idx = tasks.findIndex((t) => t.id === req.params.id);
  if (idx >= 0) tasks.splice(idx, 1);
  res.status(204).end();
}

export function tasksPageHandler(_req, res) {
  res.type("html").send(`
    <main>
      <h1 data-testid="tasks-heading">Tasks</h1>
      <form method="post" action="/api/tasks">
        <input data-testid="task-title" name="title" />
        <button type="submit">Add Task</button>
      </form>
    </main>
  `);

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
app.get("/api/health", healthHandler);
app.get("/api/tasks", listTasksHandler);
app.post("/api/tasks", createTaskHandler);
app.delete("/api/tasks/:id", deleteTaskHandler);

export default app;
