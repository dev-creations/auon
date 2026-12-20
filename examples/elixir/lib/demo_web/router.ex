defmodule DemoWeb.Router do
  use DemoWeb, :router

  scope "/", DemoWeb do
    pipe_through :browser

    live "/tasks", TasksLive, :index
  end

  scope "/api", DemoWeb do
    pipe_through :api

    get "/health", TaskController, :health
    resources "/tasks", TaskController, only: [:index, :create, :delete]
  end
end
