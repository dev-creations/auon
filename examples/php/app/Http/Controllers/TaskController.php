<?php

namespace App\Http\Controllers;

use Illuminate\Http\Request;

/**
 * @state TaskWorkflow
 * @always status == "done" => title != ""
 * @always status == "archived" => title != ""
 */
class TaskController
{
    public function index()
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
     * @http GET /api/health within 1s
     *   ok: status 200, fields { status }, contains "ok"
     */
    public function health()
    {
        return response()->json(['status' => 'ok']);
    }

    public function list()
    {
        return response()->json(['tasks' => []]);
    }

    /**
     * @http POST /api/tasks within 2s
     *   created:     status 201, body { "title": "Write docs" }, fields { id, title }
     *   empty_title: status 400, body { "title": "" }, fields { error }
     */
    public function store(Request $request)
    {
        $title = trim((string) $request->input('title', ''));
        if ($title === '') {
            return response()->json(['error' => 'title is required'], 400);
        }
        return response()->json(['id' => 'task_1', 'title' => $title], 201);
    }

    public function destroy(string $id)
    {
        return response()->noContent();
    }
}
