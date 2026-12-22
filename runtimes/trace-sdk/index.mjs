import crypto from "node:crypto";

/**
 * Generates a unique correlation ID (`flow_id`) per user action / request chain.
 */
export function createFlowId(prefix = "flow") {
  return `${prefix}_${Date.now()}_${crypto.randomBytes(3).toString("hex")}`;
}

/**
 * Lightweight tracer for Next.js Route Handlers, Server Actions & client flows.
 * Writes standardized `yanluo-driver-v1` JSONL events that can be verified directly
 * via `yanluo trace` against `@always`, `@eventually`, and `@assumes`.
 */
export function createYanluoTracer({ sink, flowId = createFlowId(), clock = () => Date.now() } = {}) {
  const t0 = clock();
  const events = [];

  function emit(event) {
    const record = {
      flow_id: event.flow_id || flowId,
      timestamp_ms: Math.max(0, clock() - t0),
      kind: event.kind,
      name: event.name ?? null,
      outcome: event.outcome ?? null,
      duration_ms: event.duration_ms ?? null,
      status_code: event.status_code ?? null,
      state: event.state ?? {},
      assumption_violated: event.assumption_violated ?? null,
    };
    events.push(record);
    if (typeof sink === "function") {
      sink(JSON.stringify(record));
    }
    return record;
  }

  return {
    flowId,
    events,
    actionStart(name, state = {}) {
      return emit({ kind: "action_start", name, state });
    },
    stateSnapshot(state) {
      return emit({ kind: "state_snapshot", state });
    },
    assumptionViolated(reason, name = null) {
      return emit({ kind: "error", name, assumption_violated: reason });
    },
    async traceEffect(name, fn, extractOutcome = (res) => res?.kind ?? res?.status ?? "ok") {
      emit({ kind: "effect_call", name });
      const started = clock();
      try {
        const res = await fn();
        const duration_ms = Math.max(0, clock() - started);
        emit({
          kind: "effect_result",
          name,
          outcome: String(extractOutcome(res)),
          duration_ms,
        });
        return res;
      } catch (err) {
        const duration_ms = Math.max(0, clock() - started);
        emit({
          kind: "effect_result",
          name,
          outcome: "network_error",
          duration_ms,
          assumption_violated: err instanceof Error ? err.message : String(err),
        });
        throw err;
      }
    },
    toJsonl() {
      return events.map((e) => JSON.stringify(e)).join("\n") + "\n";
    },
  };
}

/**
 * Next.js Route Handler wrapper: propagates `x-yanluo-flow-id` and records response time & status.
 */
export function withYanluoTrace(routeName, handler, sink) {
  return async function tracedHandler(request, context) {
    const flowId = request?.headers?.get?.("x-yanluo-flow-id") || createFlowId("http");
    const tracer = createYanluoTracer({ sink, flowId });
    tracer.actionStart(routeName);
    const started = Date.now();
    try {
      const response = await handler(request, context, tracer);
      const duration_ms = Date.now() - started;
      tracer.events.push({
        flow_id: flowId,
        timestamp_ms: duration_ms,
        kind: "effect_result",
        name: routeName,
        outcome: response?.ok ? "ok" : `http_${response?.status ?? 500}`,
        duration_ms,
        status_code: response?.status ?? 200,
        state: {},
        assumption_violated: null,
      });
      if (typeof sink === "function") {
        sink(JSON.stringify(tracer.events[tracer.events.length - 1]));
      }
      return response;
    } catch (err) {
      tracer.assumptionViolated(err instanceof Error ? err.message : String(err), routeName);
      throw err;
    }
  };
}

// Backwards-compatible aliases
