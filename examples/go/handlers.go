package main

import (
	"encoding/json"
	"net/http"
	"strings"
)

// @state TaskWorkflow
// @always status == "done" => title != ""
// @always status == "archived" => title != ""
type Task struct {
	ID     string `json:"id"`
	Title  string `json:"title"`
	Status string `json:"status"`
}

func HandleTasksPage(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "text/html; charset=utf-8")
	_, _ = w.Write([]byte(`
		<main>
			<h1 data-testid="tasks-heading">Tasks</h1>
			<form method="post" action="/api/tasks">
				<input data-testid="task-title" name="title" />
				<button type="submit">Add Task</button>
			</form>
		</main>
	`))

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
func HandleHealth(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]string{"status": "ok"})
}

func HandleListTasks(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]any{"tasks": []Task{}})
}

// @http POST /api/tasks within 2s
//   created:     status 201, body { "title": "Write docs" }, fields { id, title }
//   empty_title: status 400, body { "title": "" }, fields { error }
func HandleCreateTask(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Title string `json:"title"`
	}
	_ = json.NewDecoder(r.Body).Decode(&body)
	title := strings.TrimSpace(body.Title)
	w.Header().Set("Content-Type", "application/json")
	if title == "" {
		w.WriteHeader(http.StatusBadRequest)
		_ = json.NewEncoder(w).Encode(map[string]string{"error": "title is required"})
		return
	}
	w.WriteHeader(http.StatusCreated)
	_ = json.NewEncoder(w).Encode(Task{ID: "task_1", Title: title, Status: "open"})
}

func HandleDeleteTask(w http.ResponseWriter, r *http.Request) {
	w.WriteHeader(http.StatusNoContent)
}
