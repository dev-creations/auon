# Yanluo Driver Protocol (`yanluo-driver-v1`) & SDK

All **Yanluo** verification drivers (Code-UI driver, HTTP driver, Playwright multi-browser driver, Runtime Trace driver, and any custom external driver such as a **Unity C# bridge**) speak the same **JSON-RPC 2.0 protocol (`yanluo-driver-v1`)** over newline-delimited `stdin`/`stdout` JSON or implement the Rust trait `yanluo_driver_proto::rpc::VerificationDriver`.

---

## 1. Method Reference

| Method | Direction | Parameters | Return Value |
|---|---|---|---|
| `driver.capabilities` | Engine → Driver | `{}` | `{ protocol_version: "yanluo-driver-v1", driver_name, active, branch_control, passive_trace }` |
| `driver.reset` | Engine → Driver | `{ route, flow_id, base_url? }` | `{ ok: true }` |
| `driver.perform` | Engine → Driver | `{ scenario: ExecutableBranchScenario }` | `{ ok: true, duration_ms?, trace: TraceEvent[] }` |
| `driver.observe` | Engine → Driver | `{}` | `ObservedUiState` (`route`, `final_submitting`, `error_text`, `body_text`, `slots`, `called_effects`, `navigation_events`, `uncaught_error`) |
| `driver.list_branches` | Engine → Driver | `{}` | `{ branches: string[] }` |
| `driver.shutdown` | Engine → Driver | `{}` | `{ ok: true }` |

### CLI Usage
```bash
# Built-in Playwright browser driver (Chromium, Firefox, WebKit/Safari)
yanluo verify ./my-app --driver browser --base-url http://127.0.0.1:3000

# Any external out-of-process driver (e.g., Unity bridge, Python harness, custom CLI)
yanluo verify ./my-app --driver external --external-driver "node ./runtimes/examples/mock-external-driver.mjs"
```

---

## 2. Example: Unity C# Driver Bridge (Blueprint)

A lightweight bridge inside the Unity Editor or a test build reads newline-delimited JSON-RPC 2.0 requests from `stdin` (or via a WebSocket → stdio adapter) and serves the exact same 5 methods:

```csharp
// Sketch for a Unity Verification Driver (`yanluo-driver-v1`)
switch (req.method) {
    case "driver.capabilities":
        return Capabilities("unity-editor-driver", active: true, branchControl: false);
    case "driver.reset":
        SceneManager.LoadScene(req.params.route); // e.g., "/level-1"
        return Ok();
    case "driver.perform":
        InputSimulator.Execute(req.params.scenario.trigger, req.params.scenario.inputs);
        await WaitFrames(10);
        return Ok(trace);
    case "driver.observe":
        return new ObservedUiState {
            route = SceneManager.GetActiveScene().name,
            slots = HudInspector.ReadSlots(),
            error_text = HudInspector.ReadAlert(),
            uncaught_error = LogCapture.LastException
        };
}
```

Because spec analysis, formal model checking, contract snapshots, and the blame pipeline all live in the Rust core, **Yanluo** works identically across web apps, REST APIs, real browsers, **and** game engines.

---

## 3. Runtime Trace Format (`yanluo trace` & `runtimes/trace-sdk`)

Runtime events are recorded as JSONL (one JSON object per line) sharing a `flow_id`:

```json
{"flow_id":"flow_01","timestamp_ms":10,"kind":"action_start","name":"submit"}
{"flow_id":"flow_01","timestamp_ms":20,"kind":"state_snapshot","state":{"route":"/register","user":null,"submitting":true}}
{"flow_id":"flow_01","timestamp_ms":120,"kind":"effect_result","name":"registerUser","outcome":"ok","duration_ms":100}
{"flow_id":"flow_01","timestamp_ms":130,"kind":"state_snapshot","state":{"route":"/dashboard","user":"u_42","submitting":false}}
```

Running `yanluo trace <project> --input traces.jsonl --export-repro repro.json` causes `yanluo-driver-runtime` to automatically distinguish:
- **`ENVIRONMENT_DRIFT`** — An external effect exceeded `within`, returned an undeclared outcome, or violated an `@assumes` predicate.
- **`RUNTIME_BUG`** — All external assumptions held, yet an `@always` or `@eventually` invariant failed (with minimal repro export).
