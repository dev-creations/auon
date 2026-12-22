# Yanluo Documentation

Welcome to the Yanluo documentation. These guides explain how to use Yanluo across every supported language and verification layer — from zero-annotation discovery and formal SAT checks to live API tests, real multi-browser E2E flows, and living documentation.

## Guides

| Guide | What You Will Learn |
|---|---|
| [**Supported Platforms & Native Comments**](PLATFORMS.md) | How Yanluo works in **Node.js, PHP, Elixir, Python, Rust, Go**, and **Next.js/TypeScript** using native language comments and end-of-function `@story` blocks. |
| [**API Testing (`@http` & Live HTTP)**](API_TESTS.md) | Writing `@http` contracts, validating status codes / JSON fields / latency budgets, configuring auth plugins & `.env` accounts, and running `yanluo verify --driver http`. |
| [**Browser E2E Testing (Playwright)**](BROWSER_E2E.md) | Automatic page health checks (console, exceptions, hydration, overflow, network), Chromium/Firefox/WebKit matrix, auth isolation, Workbench live previews, and CI reports. |
| [**User Stories (`@story`) & Automatic `@cleanup`**](STORIES.md) | Embedding `@story` flows at the end inside your handler/controller/LiveView/page functions, every `@step` action & assertion, variable capture, and guaranteed `try / finally` cleanup. |
| [**Contracts, SAT Model Checking, Snapshots & Docs**](CONTRACTS_AND_CHECK.md) | Formal `@state`/`@always` SAT checking, pure logic `@case`, deterministic `@ui.action` sandboxes, blame layers, `yanluo snapshot`, `yanluo docs`, and `yanluo trace`. |

## Architecture & Protocol

- [**Architecture Overview**](ARCHITECTURE.md) — Crate breakdown, `SpecIR`, blame pipeline, and execution engine design.
- [**Driver Protocol (`yanluo-driver-v1`)**](DRIVER_PROTOCOL.md) — JSON-RPC 2.0 specification for building custom external verification drivers.
- [**Compact Contract & CLI Cheat Sheet**](../skills/yanluo/references/contract-syntax.md) — Quick reference used by both humans and AI agents.

## Examples & Playground

- [**Multi-Language Examples (`examples/`)**](../examples/README.md) — Minimal, dependency-free Task Board sketches for **Node.js**, **PHP**, **Elixir**, **Python**, **Rust**, and **Go**.
- [**Next.js App Router Playground (`playground/nextjs-register/`)**](../playground/nextjs-register/) — End-to-end TypeScript/React example demonstrating `@ui.action`, `@effect`, `@state`, `@http`, and `yanluo.snapshot.json`.
