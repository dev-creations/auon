// Referenz-Implementierung eines externen Out-of-Process `ve-driver-v1` Drivers über stdio JSON-RPC 2.0.
// Zeigt exakt das Protokoll, das z. B. eine Unity C#-Bridge oder ein benutzerdefinierter Driver spricht.
import readline from "node:readline";

let currentState = {
  route: "/",
  sync_submitting: false,
  final_submitting: false,
  error_text: null,
  body_text: "",
  slots: {},
  called_effects: [],
  navigation_events: [],
  uncaught_error: null,
};

function handle(req) {
  const { id, method, params = {} } = req;
  switch (method) {
    case "driver.capabilities":
      return {
        jsonrpc: "2.0",
        id,
        result: {
          protocol_version: "ve-driver-v1",
          driver_name: "mock-external-stdio-driver",
          active: true,
          branch_control: true,
          passive_trace: false,
        },
      };
    case "driver.reset":
      currentState = {
        route: params.route || "/",
        sync_submitting: false,
        final_submitting: false,
        error_text: null,
        body_text: "",
        slots: {},
        called_effects: [],
        navigation_events: [],
        uncaught_error: null,
      };
      return { jsonrpc: "2.0", id, result: { ok: true } };
    case "driver.perform": {
      const sc = params.scenario || {};
      const injected = sc.injected_outcome;
      if (injected && sc.target_effect) {
        currentState.called_effects.push(sc.target_effect);
      }
      for (const eff of sc.expectations || []) {
        if (eff.kind === "route") {
          currentState.route = eff.path;
          currentState.navigation_events.push(eff.path);
        } else if (eff.kind === "show_slot") {
          const val = eff.contains_field
            ? String(sc.injected_payload?.[eff.contains_field] ?? eff.contains_field)
            : `Simulated ${sc.outcome}`;
          currentState.slots[eff.slot] = val;
          if (eff.slot === "error") currentState.error_text = val;
        } else if (eff.kind === "show_text") {
          currentState.body_text += ` ${eff.text}`;
        } else if (eff.kind === "called") {
          currentState.called_effects.push(eff.function);
        }
      }
      return {
        jsonrpc: "2.0",
        id,
        result: {
          ok: true,
          trace: [
            {
              flow_id: sc.flow_id || "flow_ext",
              at_ms: 1,
              phase: "async",
              kind: "external_perform",
              message: `External driver executed ${sc.id}`,
              data: null,
            },
          ],
        },
      };
    }
    case "driver.observe":
      return { jsonrpc: "2.0", id, result: currentState };
    case "driver.list_branches":
      return { jsonrpc: "2.0", id, result: { branches: ["ok", "error"] } };
    case "driver.shutdown":
      return { jsonrpc: "2.0", id, result: { ok: true } };
    default:
      return {
        jsonrpc: "2.0",
        id,
        error: { code: -32601, message: `Method not found: ${method}` },
      };
  }
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on("line", (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  const req = JSON.parse(trimmed);
  const resp = handle(req);
  process.stdout.write(JSON.stringify(resp) + "\n");
  if (req.method === "driver.shutdown") process.exit(0);
});
