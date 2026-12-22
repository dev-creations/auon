export interface RuntimeTraceEvent {
  flow_id: string;
  timestamp_ms: number;
  kind: "action_start" | "effect_call" | "effect_result" | "state_snapshot" | "error";
  name: string | null;
  outcome: string | null;
  duration_ms: number | null;
  status_code: number | null;
  state: Record<string, unknown>;
  assumption_violated: string | null;
}

export interface YanluoTracer {
  flowId: string;
  events: RuntimeTraceEvent[];
  actionStart(name: string, state?: Record<string, unknown>): RuntimeTraceEvent;
  stateSnapshot(state: Record<string, unknown>): RuntimeTraceEvent;
  assumptionViolated(reason: string, name?: string | null): RuntimeTraceEvent;
  traceEffect<T>(
    name: string,
    fn: () => Promise<T>,
    extractOutcome?: (res: T) => string
  ): Promise<T>;
  toJsonl(): string;
}


export function createFlowId(prefix?: string): string;
export function createYanluoTracer(options?: {
  sink?: (line: string) => void;
  flowId?: string;
  clock?: () => number;
}): YanluoTracer;
export function withYanluoTrace<TReq, TCtx, TRes>(
  routeName: string,
  handler: (req: TReq, ctx: TCtx, tracer: YanluoTracer) => Promise<TRes>,
  sink?: (line: string) => void
): (req: TReq, ctx: TCtx) => Promise<TRes>;
