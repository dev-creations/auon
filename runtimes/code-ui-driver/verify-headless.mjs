import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { Window } from "happy-dom";

const require = createRequire(import.meta.url);

function parseArgs(argv) {
  const args = {};
  for (let i = 2; i < argv.length; i++) {
    if (argv[i] === "--manifest") args.manifest = argv[++i];
    else if (argv[i] === "--cache") args.cache = argv[++i];
  }
  if (!args.manifest || !args.cache) {
    throw new Error("Usage: node verify-headless.mjs --manifest <path> --cache <dir>");
  }
  return args;
}

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

function setupGlobals(win) {
  globalThis.window = win;
  globalThis.document = win.document;
  Object.defineProperty(globalThis, "navigator", {
    value: win.navigator,
    configurable: true,
    writable: true,
  });
  globalThis.HTMLElement = win.HTMLElement;
  globalThis.HTMLInputElement = win.HTMLInputElement;
  globalThis.HTMLTextAreaElement = win.HTMLTextAreaElement;
  globalThis.FormData = win.FormData;
  globalThis.Headers = win.Headers || globalThis.Headers;
  globalThis.Event = win.Event;
  globalThis.CustomEvent = win.CustomEvent;
  globalThis.MutationObserver = win.MutationObserver;
  globalThis.Node = win.Node;
  globalThis.NodeFilter = win.NodeFilter;
  globalThis.Element = win.Element;
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
  globalThis.matchMedia = win.matchMedia || (() => ({
    matches: false,
    addListener() {},
    removeListener() {},
    addEventListener() {},
    removeEventListener() {},
  }));
  globalThis.requestAnimationFrame = (cb) => setTimeout(cb, 0);
  globalThis.cancelAnimationFrame = (id) => clearTimeout(id);
}

function routesMatch(expectedPattern, observedRoute) {
  const norm = (s) => (String(s || "/").split("?")[0].replace(/\/+$/, "") || "/");
  const e = norm(expectedPattern);
  const o = norm(observedRoute);
  if (e === o) return true;
  const es = e.split("/").filter(Boolean);
  const os = o.split("/").filter(Boolean);
  if (es.length !== os.length) return false;
  for (let i = 0; i < es.length; i++) {
    if (
      (es[i].startsWith("[") && es[i].endsWith("]")) ||
      (es[i].startsWith("{") && es[i].endsWith("}")) ||
      es[i] === "*"
    ) {
      continue;
    }
    if (es[i] !== os[i]) return false;
  }
  return true;
}

function evaluateExpectations(scenario, observed, raceCheckResult) {
  const checks = [];

  if (observed.uncaught_error) {
    checks.push({
      label: "no_uncaught_error",
      passed: false,
      detail: `Unbehandelter Fehler in Komponente: ${observed.uncaught_error}`,
    });
  } else {
    checks.push({
      label: "no_uncaught_error",
      passed: true,
      detail: "Kein unbehandelter Laufzeitfehler",
    });
  }

  // Always check no stuck loading state (@eventually submitting => !submitting)
  // Distinguish a stuck async spinner from intentional validation-disabled (empty required input,
  // including forms like DeckBulkImport that clear inputs to "" on success).
  const stuckSubmitting =
    observed.final_submitting &&
    (observed.called_effects.length > 0 || Boolean(scenario.injected_outcome)) &&
    !observed.inputs_cleared_after_submit;
  checks.push({
    label: "no_stuck_submitting",
    passed: !stuckSubmitting,
    detail: stuckSubmitting
      ? "Submit-Button blieb nach Abschluss deaktiviert (stuck loading!)"
      : "Submit-Zustand sauber zurückgesetzt",
  });

  if (raceCheckResult) {
    checks.push(raceCheckResult);
  }

  for (const eff of scenario.expectations) {
    if (eff.kind === "route") {
      const ok = routesMatch(eff.path, observed.route);
      checks.push({
        label: `route "${eff.path}"`,
        passed: ok,
        detail: ok
          ? `Route ist "${observed.route}"`
          : `Erwartet "${eff.path}", beobachtet "${observed.route}"`,
      });
    } else if (eff.kind === "show_slot") {
      const slotText =
        eff.slot === "error"
          ? observed.error_text || observed.slots[eff.slot] || null
          : observed.slots[eff.slot] || null;

      if (!slotText) {
        checks.push({
          label: eff.contains_field
            ? `show ${eff.slot}(${eff.contains_field})`
            : `show ${eff.slot}`,
          passed: false,
          detail: `UI-Slot "${eff.slot}" wurde nicht gerendert`,
        });
      } else if (eff.contains_field) {
        const expectedVal = scenario.injected_payload?.[eff.contains_field];
        const expectedStr = expectedVal !== undefined ? String(expectedVal) : eff.contains_field;
        const ok = slotText.includes(expectedStr);
        checks.push({
          label: `show ${eff.slot}(${eff.contains_field})`,
          passed: ok,
          detail: ok
            ? `Slot "${eff.slot}" zeigt Code-Artefakt "${expectedStr}" (${slotText})`
            : `Slot "${eff.slot}" zeigt "${slotText}", enthält aber nicht "${expectedStr}"`,
        });
      } else {
        checks.push({
          label: `show ${eff.slot}`,
          passed: true,
          detail: `Slot "${eff.slot}" sichtbar: "${slotText}"`,
        });
      }
    } else if (eff.kind === "show_text") {
      const body = observed.body_text || "";
      const ok = body.includes(eff.text);
      checks.push({
        label: `show text("${eff.text}")`,
        passed: ok,
        detail: ok
          ? `Text "${eff.text}" im gerenderten DOM gefunden`
          : `Text "${eff.text}" nicht im DOM gefunden (Ausschnitt: "${body.slice(0, 140)}")`,
      });
    } else if (eff.kind === "hide_slot") {
      const present = Boolean(observed.slots[eff.slot]);
      checks.push({
        label: `hide ${eff.slot}`,
        passed: !present,
        detail: !present
          ? `Slot "${eff.slot}" ist verborgen`
          : `Slot "${eff.slot}" ist unerwartet sichtbar`,
      });
    } else if (eff.kind === "not_called") {
      const called = observed.called_effects.includes(eff.function);
      checks.push({
        label: `!${eff.function}`,
        passed: !called,
        detail: !called
          ? `Effekt "${eff.function}" wurde wie erwartet nicht aufgerufen`
          : `Effekt "${eff.function}" wurde unerwartet aufgerufen`,
      });
    } else if (eff.kind === "called") {
      const called = observed.called_effects.includes(eff.function);
      checks.push({
        label: `call ${eff.function}`,
        passed: called,
        detail: called
          ? `Effekt "${eff.function}" wurde aufgerufen`
          : `Effekt "${eff.function}" wurde nicht aufgerufen`,
      });
    }
  }

  return checks;
}

async function main() {
  const args = parseArgs(process.argv);
  const manifest = JSON.parse(fs.readFileSync(args.manifest, "utf8"));
  const bundlePath = path.resolve(args.cache, "sandbox-headless.cjs");

  const win = new Window({ url: "http://localhost:4173/en/register" });
  setupGlobals(win);

  const mod = require(bundlePath);
  const results = [];

  for (const scenario of manifest.scenarios) {
    const start = Date.now();
    win.document.body.innerHTML = '<div id="ve-headless-root"></div>';
    const container = win.document.getElementById("ve-headless-root");

    const { runtime, root, setReactInputValue } = mod.mountSandbox(container);
    runtime.setMode("headless");
    runtime.setFlowId(scenario.flow_id || `flow_${scenario.id}`);
    runtime.setEffectOverrides(scenario.effect_overrides || {});
    runtime.reset(scenario.route);

    if (scenario.target_effect && scenario.injected_outcome) {
      runtime.setPreselect(scenario.target_effect, {
        outcome: scenario.injected_outcome,
        payload: scenario.injected_payload,
      });
    }

    await sleep(30);

    // Fill inputs deterministically (supports standard `name` as well as `data-testid`)
    for (const [name, value] of Object.entries(scenario.inputs || {})) {
      const el = win.document.querySelector(
        `input[name="${name}"], textarea[name="${name}"], [data-testid*="${name}"]`
      );
      if (el) {
        setReactInputValue(el, value);
      }
    }
    await sleep(20);

    const triggerAction = () => {
      const btn = win.document.querySelector('button[type="submit"]');
      const form = win.document.querySelector("form");
      if (btn) {
        btn.click();
      } else if (form) {
        form.dispatchEvent(new win.Event("submit", { bubbles: true, cancelable: true }));
      }
    };

    // Trigger submit
    triggerAction();

    // Observe sync state immediately (before 12ms async branch resolves)
    await sleep(4);
    const syncSubmitting = Boolean(
      win.document.querySelector('button[type="submit"]')?.disabled
    );

    // P6 Race-Condition Check: simulate accidental double-click during pending async effect!
    let raceCheckResult = null;
    if (scenario.check_race_condition && scenario.target_effect) {
      triggerAction();
    }

    // Wait for async branch, react-hook-form / zod resolvers, and React commit to settle
    await sleep(90);

    const snap = runtime.getSnapshot();
    if (scenario.check_race_condition && scenario.target_effect) {
      const invokeCount = snap.calledEffects.filter((e) => e === scenario.target_effect).length;
      const raceSafe = invokeCount <= 1;
      raceCheckResult = {
        label: "no_double_submit_race",
        passed: raceSafe,
        detail: raceSafe
          ? `Doppelklick während Pending blockiert (${invokeCount} Aufruf von ${scenario.target_effect})`
          : `Race-Condition: Doppelklick während Pending löste ${invokeCount}x ${scenario.target_effect} aus!`,
      };
    }

    const filledNames = Object.entries(scenario.inputs || {})
      .filter(([, v]) => String(v || "").trim().length > 0)
      .map(([k]) => k);
    const inputsClearedAfterSubmit =
      filledNames.length > 0 &&
      filledNames.every((name) => {
        const el = win.document.querySelector(
          `input[name="${name}"], textarea[name="${name}"], [data-testid*="${name}"]`
        );
        return el && String(el.value || "").trim().length === 0;
      });

    const observed = {
      route: snap.dom.route,
      sync_submitting: syncSubmitting,
      final_submitting: snap.dom.submitting,
      inputs_cleared_after_submit: inputsClearedAfterSubmit,
      error_text: snap.dom.errorText,
      body_text: snap.dom.bodyText,
      slots: snap.dom.slots,
      called_effects: snap.calledEffects,
      navigation_events: snap.navigationEvents,
      uncaught_error: snap.uncaughtError,
    };

    const checks = evaluateExpectations(scenario, observed, raceCheckResult);
    const passed = checks.every((c) => c.passed);

    results.push({
      scenario_id: scenario.id,
      flow_id: scenario.flow_id || snap.flowId,
      component: scenario.component,
      outcome: scenario.outcome,
      passed,
      blame: passed ? null : "UI_RUNTIME_DEFECT",
      duration_ms: Date.now() - start,
      observed,
      checks,
      trace: snap.trace.map((t) => ({
        flow_id: t.flow_id || snap.flowId,
        at_ms: t.atMs ?? 0,
        phase: t.phase,
        kind: t.kind,
        message: t.message,
        data: t.data ?? null,
      })),
    });

    root.unmount();
  }

  const passedCount = results.filter((r) => r.passed).length;
  const report = {
    driver: "nextjs-code-ui-driver",
    passed: passedCount === results.length,
    total_branches: results.length,
    passed_branches: passedCount,
    failed_branches: results.length - passedCount,
    results,
  };

  process.stdout.write(JSON.stringify(report));
}

main().catch((err) => {
  console.error(err?.stack || String(err));
  process.exit(1);
});
