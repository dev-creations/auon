defmodule DemoWeb.TasksLive do
  use DemoWeb, :live_view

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
