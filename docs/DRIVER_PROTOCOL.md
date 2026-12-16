# Auon Driver-Protokoll (`ve-driver-v1`) & SDK

Alle Verifikations-Driver von **Auon** (`auon` — Code-UI-Driver, HTTP-Driver, Playwright Browser-Driver, Runtime-Trace-Driver sowie beliebige externe Driver wie eine **Unity C#-Bridge**) sprechen dasselbe **JSON-RPC-2.0-Protokoll (`ve-driver-v1`)** über `stdin`/`stdout` (zeilenbasiertes JSON) oder den Rust-Trait `auon_driver_proto::rpc::VerificationDriver`.

---

## 1. Methoden-Übersicht

| Methode | Richtung | Parameter | Rückgabe |
|---|---|---|---|
| `driver.capabilities` | Engine → Driver | `{}` | `{ protocol_version: "ve-driver-v1", driver_name, active, branch_control, passive_trace }` |
| `driver.reset` | Engine → Driver | `{ route, flow_id, base_url? }` | `{ ok: true }` |
| `driver.perform` | Engine → Driver | `{ scenario: ExecutableBranchScenario }` | `{ ok: true, duration_ms?, trace: TraceEvent[] }` |
| `driver.observe` | Engine → Driver | `{}` | `ObservedUiState` (`route`, `final_submitting`, `error_text`, `body_text`, `slots`, `called_effects`, `navigation_events`, `uncaught_error`) |
| `driver.list_branches` | Engine → Driver | `{}` | `{ branches: string[] }` |
| `driver.shutdown` | Engine → Driver | `{}` | `{ ok: true }` |

### Aufruf über die CLI
```powershell
# Eingebauter Playwright Browser-Driver
auon verify ./mein-projekt --driver browser --base-url http://127.0.0.1:3000

# Beliebiger externer Driver (z. B. Unity-Bridge, Python-Harness, Custom CLI)
auon verify ./mein-projekt --driver external --external-driver "node ./runtimes/examples/mock-external-driver.mjs"
```

---

## 2. Beispiel: Unity C#-Driver-Bridge (Blaupause)

Eine kleine Bridge im Unity-Editor oder Test-Build liest zeilenweise JSON-RPC-2.0-Anfragen über `stdin` (oder WebSocket → stdio-Adapter) und bedient exakt dieselben 5 Methoden:

```csharp
// Beispiel-Skizze für einen Unity-Verification-Driver (`ve-driver-v1`)
switch (req.method) {
    case "driver.capabilities":
        return Capabilities("unity-editor-driver", active: true, branchControl: false);
    case "driver.reset":
        SceneManager.LoadScene(req.params.route); // z. B. "/level-1"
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

Da die gesamte Spec-Analyse, der formale Model-Checker, die Contract-Snapshots und die Blame-Pipeline vollständig im Rust-Kern liegen, funktioniert **Auon** unverändert mit Web-Apps, REST-APIs, echten Browsern **und** Unity-Spielen.

---

## 3. Laufzeit-Trace-Format (`auon trace` & `runtimes/trace-sdk`)

Laufzeit-Events werden als JSONL (ein JSON-Objekt pro Zeile) mit gemeinsamer `flow_id` aufgezeichnet:

```json
{"flow_id":"flow_01","timestamp_ms":10,"kind":"action_start","name":"submit"}
{"flow_id":"flow_01","timestamp_ms":20,"kind":"state_snapshot","state":{"route":"/register","user":null,"submitting":true}}
{"flow_id":"flow_01","timestamp_ms":120,"kind":"effect_result","name":"registerUser","outcome":"ok","duration_ms":100}
{"flow_id":"flow_01","timestamp_ms":130,"kind":"state_snapshot","state":{"route":"/dashboard","user":"u_42","submitting":false}}
```

Mit `auon trace <project> --input traces.jsonl --export-repro repro.json` trennt `auon-driver-runtime` vollautomatisch:
- **`ENVIRONMENT_DRIFT`** — Ein externer Effekt überschritt `within`, lieferte ein undeklariertes Outcome oder verletzte eine `@assumes`-Annahme.
- **`RUNTIME_BUG`** — Alle externen Annahmen hielten, aber eine `@always`- oder `@eventually`-Invariante wurde verletzt (inkl. minimalem Repro-Export).
