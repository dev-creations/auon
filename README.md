# Auon (`auon`)

Vollständige End-to-End-Verifikations-Engine in **Rust** mit formalem Model-Checker, modularen **Runtime-Plugins** (Next.js, Python FastAPI/Django, PHP Laravel), deterministischem **Code-UI-Driver**, interaktiver **Auon Workbench**, nativem **HTTP/API-Driver**, modularem **Playwright Browser-Driver** (**Chromium, Firefox & WebKit/Safari** inkl. co-located `@story` E2E-Flows & automatischem `@cleanup`), **Lebender Produkt-Dokumentation** (`auon docs`), **SQLite Run-Historie** (`.auon/history.sqlite`), **konfigurierbaren KI-Agent-Logs** (`.auon/logs/`) und **CI/CD-Reporting** (`auon verify --ci --junit --summary`).

Siehe [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) für die Architektur und [docs/DRIVER_PROTOCOL.md](docs/DRIVER_PROTOCOL.md) für das einheitliche JSON-RPC-2.0-Protokoll (`ve-driver-v1`, inkl. Unity-Bridge-Blaupause).

---

## Quickstart

### 1. Isolierter Next.js-Prototyp (`playground/nextjs-register`)
```powershell
# Spec-Check (JSDoc-Contracts + TS-Typen + OXC-UI-Analyse + formaler SAT-Model-Checker)
cargo run -p auon-cli -- check ./playground/nextjs-register

# Contract-Snapshot anlegen / gegen stille Drift prüfen
cargo run -p auon-cli -- snapshot ./playground/nextjs-register --update
cargo run -p auon-cli -- check ./playground/nextjs-register --snapshot

# Vollständige deterministische Verifikation (Model + Static UI + Headless Code-UI + Race-Check)
cargo run -p auon-cli -- verify ./playground/nextjs-register

# Interaktive Auon Workbench starten (deterministische Webanwendung im Browser)
cargo run -p auon-cli -- workbench ./playground/nextjs-register --port 4173

# Lebende, verifizierte Produkt-Dokumentation (Markdown oder HTML) erzeugen
cargo run -p auon-cli -- docs ./playground/nextjs-register --format html --out docs/product-spec.html
```

### 2. Reale Projekte (Next.js, Python FastAPI/Django, PHP Laravel)
```powershell
# Zero-Annotation Discovery (Pages, Route-Groups, API-Routen, interaktive Client-Komponenten)
cargo run -p auon-cli -- discover ./my-app

# Interaktive Auon Workbench starten (liest auon.config.json)
cargo run -p auon-cli -- workbench ./my-app --port 4174

# CI/CD-Modus mit JUnit-XML & GitHub Step Summary
cargo run -p auon-cli -- verify ./my-app --driver all --ci --junit auon-junit.xml --summary auon-summary.md
```

### 3. Multi-Driver E2E & Runtime-Verifikation
```powershell
# Nativer Rust HTTP/API-Driver ("curl-Driver" -> BACKEND_DEFECT)
cargo run -p auon-cli -- verify ./runtimes/code-ui-driver/workbench --driver http --base-url http://127.0.0.1:4174

# Echter Playwright Browser-Driver (Chromium, Firefox oder WebKit/Safari -> BROWSER_DEFECT)
cargo run -p auon-cli -- verify ./my-app --driver browser --base-url http://127.0.0.1:3000

# Alle Driver kombiniert in der strikten Blame-Pipeline
cargo run -p auon-cli -- verify ./my-app --driver all --base-url http://127.0.0.1:3000

# Beliebiger externer Driver (z. B. Unity-Bridge)
cargo run -p auon-cli -- verify ./playground/nextjs-register --driver external --external-driver "node ./runtimes/examples/mock-external-driver.mjs"

# Laufzeit-Traces (JSONL mit flow_id) gegen Invarianten & @assumes prüfen + Repro exportieren
cargo run -p auon-cli -- trace ./playground/nextjs-register --input traces.jsonl --export-repro repro.json
```

---

## Projektstruktur

- `crates/` — Produkt-Engine in Rust (8 Crates):
  - `auon-ir` — Kanonische `SpecIR`, Diagnostik, Blame-Ebenen, dynamisches Routen-Matching, Konfiguration (`auon.config.json`) & Contract-Snapshots (`auon.snapshot.json`)
  - `auon-analyzer` — Nativer Rust-TS/TSX-Scanner (`oxc_parser`), JSDoc-Contract-Parser (`@case`, `@ui.action`, `@http`, `@story`, `@cleanup`), modulare Runtime-Plugins (Next.js App-Router, Python FastAPI/Django, PHP Laravel, Generic TS), Overlay-Merger
  - `auon-model-checker` — Reiner Rust-SAT-/Domain-Model-Checker (`VE001`–`VE012`, `VE101`–`VE106`) + wiederverwendbarer Ausdrucks-Evaluator
  - `auon-driver-proto` — Einheitliches JSON-RPC-2.0-Protokoll (`ve-driver-v1`), `VerificationDriver`-Trait & `StdioJsonRpcDriver`
  - `auon-driver-http` — Nativer Rust HTTP/1.1 „curl“-Driver (`BACKEND_DEFECT`)
  - `auon-driver-runtime` — Passiver Laufzeit-Trace- & Invarianten-Verifier (`ENVIRONMENT_DRIFT` vs. `RUNTIME_BUG` + Repro-Export)
  - `auon-engine` — Modularer `EngineRegistry`-Orchestrator, Blame-Pipeline, Coverage, Living DocGen, SQLite Run-History (`.auon/history.sqlite`), strukturierte KI-Agent-Logs (`.auon/logs/`), CI-Reporter (JUnit/Summary), Snapshots & modularer Workbench-Server
  - `auon-cli` — CLI `auon` (`discover`, `check`, `snapshot`, `verify`, `trace`, `workbench`, `docs`)
- `runtimes/` — Ausführbare Driver & SDKs:
  - `runtimes/code-ui-driver/` (`auon-code-ui-driver`) — Deterministischer Next.js-Bundler (`esbuild`), Virtual-Shims, Effect-Interception, Headless Branch-/Logik-/API-Verifier & typgeprüfte Auon Workbench UI
  - `runtimes/browser-driver/` (`auon-browser-driver`) — Modularer Playwright Browser-Driver (**Chromium, Firefox, WebKit/Safari**) inkl. Live-Screencast, co-located `@story`-Runner & garantiertem `@cleanup`
  - `runtimes/trace-sdk/` (`auon-trace-sdk`) — Leichtgewichtiges Next.js/Node Runtime-Trace-SDK
  - `runtimes/examples/` — Externer Referenz-Driver (`mock-external-driver.mjs`)
- `skills/auon/` — Installierbarer Agent-Skill ([SKILL.md](skills/auon/SKILL.md) + [contract-syntax.md](skills/auon/references/contract-syntax.md)) für KI-Coding-Agents (Claude Code, Codex, Antigravity, Cursor)
- `docs/` — [ARCHITECTURE.md](docs/ARCHITECTURE.md) & [DRIVER_PROTOCOL.md](docs/DRIVER_PROTOCOL.md)
- `playground/` — Isolierte Test-Projekte & Overlays (`nextjs-register/`, `huatong.overlay.ts`), rückstandsfrei entfernbar

---

## Agent-Skill installieren (für KI-Coding-Agents)

Der Skill liegt im offenen Agent-Skills-Format unter `skills/auon/SKILL.md` und bringt KI-Agents (Claude Code, Codex, Cursor, Antigravity, Gemini CLI) den kompletten Auon-Workflow (`@case`, `@http`, `@ui.action`, `@story` + `@cleanup` + `auon verify`) bei:

```bash
# Direkt aus dem Git-Repository (Agent-Skills-Standard)
npx skills add dev-creations/auon --skill auon

# Oder lokal ins Projekt / globale Skills-Verzeichnis kopieren
cp -r ./skills/auon ~/.agents/skills/auon
```
