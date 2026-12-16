// Dogfooding (P7): Die Verification Engine verifiziert die Contracts ihrer eigenen Workbench!

export type WorkbenchActionResult =
  | { kind: "ok"; passedBranches: number }
  | { kind: "spec_defect"; message: string }
  | { kind: "build_error"; message: string };

/**
 * Zustand der Verification Workbench UI.
 *
 * @state WorkbenchState
 * @always paused => pendingIntercept != null
 * @always verifying => !idle
 * @eventually verifying => within 10s !verifying
 */
export interface WorkbenchState {
  mode: "pause" | "preselect";
  paused: boolean;
  pendingIntercept: string | null;
  verifying: boolean;
  idle: boolean;
  lastError: string | null;
}

/**
 * Startet die vollständige Headless-Branch-Verifikation über `/api/verify`.
 *
 * @http POST /api/verify within 10s
 *   ok: status 200, fields { overall_passed, model_report }
 *
 * @returns.async within 10s
 *   ok:          { passedBranches }
 *   spec_defect: { message }
 *   build_error: { message }
 */
export async function verifyAllBranches(): Promise<WorkbenchActionResult> {
  const res = await fetch("/api/verify", { method: "POST" });
  if (!res.ok) {
    return { kind: "build_error", message: `HTTP ${res.status}` };
  }
  const data = (await res.json()) as {
    model_report?: { spec_valid?: boolean };
    driver_report?: { passed_branches?: number };
  };
  if (data.model_report && !data.model_report.spec_valid) {
    return { kind: "spec_defect", message: "Spec-Prüfung fehlgeschlagen" };
  }
  return {
    kind: "ok",
    passedBranches: data.driver_report?.passed_branches ?? 0,
  };
}

/**
 * Lädt Analyse & Sandbox-Bundle über `/api/reanalyze` neu.
 *
 * @http POST /api/reanalyze within 5s
 *   ok: status 200, fields { spec, manifest }
 *
 * @returns.async within 5s
 *   ok:          { passedBranches }
 *   spec_defect: { message }
 *   build_error: { message }
 */
export async function reanalyzeProject(): Promise<WorkbenchActionResult> {
  const res = await fetch("/api/reanalyze", { method: "POST" });
  if (!res.ok) {
    return { kind: "build_error", message: `HTTP ${res.status}` };
  }
  return { kind: "ok", passedBranches: 0 };
}

/**
 * Liefert den aktuellen Engine-Zustand über `/api/state`.
 *
 * @http GET /api/state within 1s
 *   ok: status 200, fields { spec, model_report, manifest }
 */
export async function fetchWorkbenchState(): Promise<unknown> {
  const res = await fetch("/api/state");
  return res.json();
}
