defmodule DemoWeb.TaskController do
  use DemoWeb, :controller

  # @state TaskWorkflow
  # @always status == "done" => title != ""
  # @always status == "archived" => title != ""

  @doc """
  @http GET /api/health within 1s
    ok: status 200, fields { status }, contains "ok"
  """
  def health(conn, _params) do
    json(conn, %{status: "ok"})
  end

  def index(conn, _params) do
    json(conn, %{tasks: []})
  end

  # @http POST /api/tasks within 2s
  #   created:     status 201, body { "title": "Write docs" }, fields { id, title }
  #   empty_title: status 400, body { "title": "" }, fields { error }
  def create(conn, %{"title" => title}) when byte_size(title) > 0 do
    conn |> put_status(:created) |> json(%{id: "task_1", title: title})
  end

  def create(conn, _params) do
    conn |> put_status(:bad_request) |> json(%{error: "title is required"})
  end

  def delete(conn, %{"id" => _id}) do
    send_resp(conn, :no_content, "")
  end
end
