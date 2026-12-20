package main

import (
	"log"
	"net/http"
)

func newMux() *http.ServeMux {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /tasks", HandleTasksPage)
	mux.HandleFunc("GET /api/health", HandleHealth)
	mux.HandleFunc("GET /api/tasks", HandleListTasks)
	mux.HandleFunc("POST /api/tasks", HandleCreateTask)
	mux.HandleFunc("DELETE /api/tasks/{id}", HandleDeleteTask)
	return mux
}

func main() {
	log.Fatal(http.ListenAndServe(":8080", newMux()))
}
