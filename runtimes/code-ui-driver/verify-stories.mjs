import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import crypto from "node:crypto";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";
import { Window } from "happy-dom";
import { buildBundle } from "./build-bundle.mjs";

const require = createRequire(import.meta.url);
const __filename = fileURLToPath(import.meta.url);

function parseArgs(argv) {
  const args = { streamProgress: false, concurrency: Math.min(Math.max(2, os.cpus().length - 1), 6) };
  for (let i = 2; i < argv.length; i++) {
    if (argv[i] === "--manifest") args.manifest = argv[++i];
    else if (argv[i] === "--cache") args.cache = argv[++i];
    else if (argv[i] === "--stream-progress") args.streamProgress = true;
    else if (argv[i] === "--concurrency") args.concurrency = Math.max(1, Number(argv[++i]) || 4);
  }
  if (!args.manifest || !args.cache) {
    throw new Error("Usage: node verify-stories.mjs --manifest <path> --cache <dir> [--stream-progress]");
  }
  return args;
}

function emitProgress(enabled, payload) {
  if (!enabled) return;
  try {
    process.stderr.write(`VE_PROGRESS:${JSON.stringify(payload)}\n`);
  } catch {}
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
  globalThis.HTMLSelectElement = win.HTMLSelectElement;
  globalThis.FormData = win.FormData;
  globalThis.Headers = win.Headers || globalThis.Headers;
  globalThis.Event = win.Event;
  globalThis.CustomEvent = win.CustomEvent;
  globalThis.MouseEvent = win.MouseEvent;
  globalThis.KeyboardEvent = win.KeyboardEvent;
  globalThis.MutationObserver = win.MutationObserver;
  globalThis.Node = win.Node;
  globalThis.NodeFilter = win.NodeFilter;
  globalThis.Element = win.Element;
  globalThis.DocumentFragment = win.DocumentFragment;
  globalThis.DOMException = win.DOMException || globalThis.DOMException;
  globalThis.getComputedStyle = win.getComputedStyle.bind(win);
  globalThis.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} };
  globalThis.IntersectionObserver = class { observe() {} unobserve() {} disconnect() {} };
  const mm = win.matchMedia || (() => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
  win.matchMedia = mm;
  globalThis.matchMedia = mm;
  globalThis.requestAnimationFrame = (cb) => setTimeout(cb, 0);
  globalThis.cancelAnimationFrame = (id) => clearTimeout(id);
  globalThis.localStorage = win.localStorage;
  globalThis.sessionStorage = win.sessionStorage;
  win.scrollTo = () => {};
  win.print = () => {};
  if (win.HTMLMediaElement && win.HTMLMediaElement.prototype) {
    win.HTMLMediaElement.prototype.play = () => Promise.resolve();
    win.HTMLMediaElement.prototype.pause = () => {};
    win.HTMLMediaElement.prototype.load = () => {};
  }
  globalThis.Audio = class FakeAudio {
    constructor(src) { this.src = src || ""; this.paused = true; }
    play() { this.paused = false; return Promise.resolve(); }
    pause() { this.paused = true; }
    addEventListener() {}
    removeEventListener() {}
  };
  win.Audio = globalThis.Audio;
  if (win.HTMLDialogElement && win.HTMLDialogElement.prototype) {
    if (!win.HTMLDialogElement.prototype.showModal) {
      win.HTMLDialogElement.prototype.showModal = function () { this.setAttribute("open", ""); };
    }
    if (!win.HTMLDialogElement.prototype.close) {
      win.HTMLDialogElement.prototype.close = function () { this.removeAttribute("open"); };
    }
  }
  if (win.HTMLCanvasElement && win.HTMLCanvasElement.prototype) {
    win.HTMLCanvasElement.prototype.getContext = function () {
      return {
        createImageData: (w, h) => ({ data: new Uint8ClampedArray(Math.max(1, w * h * 4)), width: w, height: h }),
        getImageData: (_x, _y, w, h) => ({ data: new Uint8ClampedArray(Math.max(1, w * h * 4)), width: w, height: h }),
        putImageData() {},
        fillRect() {},
        clearRect() {},
        beginPath() {},
        moveTo() {},
        lineTo() {},
        stroke() {},
        fill() {},
        scale() {},
        translate() {},
        save() {},
        restore() {},
      };
    };
    win.HTMLCanvasElement.prototype.toDataURL = () => "data:image/png;base64,";
  }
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
    if ((es[i].startsWith("[") && es[i].endsWith("]")) || (es[i].startsWith("{") && es[i].endsWith("}")) || es[i] === "*") continue;
    if (es[i] !== os[i]) return false;
  }
  return true;
}

function isSubsetMatch(actual, expected) {
  if (expected === actual) return true;
  if (expected === null || actual === null || typeof expected !== "object" || typeof actual !== "object") {
    return false;
  }
  for (const [k, v] of Object.entries(expected)) {
    if (!(k in actual)) return false;
    if (!isSubsetMatch(actual[k], v)) return false;
  }
  return true;
}

function findElementByTarget(doc, target) {
  const raw = String(target || "").trim();
  if (!raw) return null;
  // 1. Direct CSS selector if it looks like one or a standard form tag name
  if (/^[#.\[]/.test(raw) || raw.includes("[") || /^(?:textarea|input|select|button|form|summary|main|aside|section|article|nav|h1|h2)$/i.test(raw)) {
    try {
      const direct = doc.querySelector(raw);
      if (direct) return direct;
    } catch {}
  }
  // 2. Exact data-testid or data-token or name or id
  const byAttr =
    doc.querySelector(`[data-testid="${raw}"]`) ||
    doc.querySelector(`[data-token="${raw}"]`) ||
    doc.querySelector(`[name="${raw}"]`) ||
    doc.getElementById(raw);
  if (byAttr) return byAttr;

  // 3. Input/textarea by placeholder or aria-label
  for (const el of doc.querySelectorAll("input, textarea, select")) {
    const ph = (el.getAttribute("placeholder") || "").toLowerCase();
    const al = (el.getAttribute("aria-label") || "").toLowerCase();
    if (ph.includes(raw.toLowerCase()) || al.includes(raw.toLowerCase())) return el;
  }

  // 4. Interactive element by visible text
  const wanted = raw.toLowerCase();
  const candidates = Array.from(
    doc.querySelectorAll('button, a, label, summary, [role="button"], [role="option"], [role="checkbox"], [role="radio"], [role="tab"], input[type="submit"], [data-token]')
  );
  // Exact text match first
  for (const el of candidates) {
    const txt = (el.textContent || el.value || "").replace(/\s+/g, " ").trim().toLowerCase();
    if (txt === wanted) return el;
  }
  // Substring text match
  for (const el of candidates) {
    const txt = (el.textContent || el.value || "").replace(/\s+/g, " ").trim().toLowerCase();
    if (txt.includes(wanted)) return el;
  }
  return null;
}

function setCheckboxState(el, checked) {
  if (!el) return;
  if (el.tagName === "INPUT" && (el.type === "checkbox" || el.type === "radio")) {
    if (Boolean(el.checked) !== Boolean(checked)) {
      el.click();
    }
    return;
  }
  const role = el.getAttribute?.("role");
  if (role === "checkbox" || role === "switch") {
    const cur = el.getAttribute("aria-checked") === "true" || el.getAttribute("data-state") === "checked";
    if (cur !== Boolean(checked)) el.click();
    return;
  }
  el.click();
}

function findOutcomePayload(effects, effectName, outcomeName) {
  const eff = (effects || []).find(
    (e) => e.function_name === effectName || e.member_path === effectName
  );
  if (eff) {
    const out = (eff.outcomes || []).find((o) => o.name === outcomeName);
    if (out) return out.symbolic_payload;
  }
  if (outcomeName === "network_error") return { _veHttp: { networkError: true } };
  if (outcomeName === "ok") {
    if (String(effectName).includes("/api/decks") && String(effectName).startsWith("GET ")) {
      return { _veHttp: { status: 200, body: { decks: [{ id: "deck-1", name: "HSK 1 Basics", containsVocable: false }] } } };
    }
    if (String(effectName) === "POST /api/decks") {
      return { _veHttp: { status: 200, body: { deckId: "deck-new-1" } } };
    }
    if (String(effectName) === "POST /api/subscription") {
      return { _veHttp: { status: 200, body: { url: "/en/subscription?success=1" } } };
    }
    return { _veHttp: { status: 200, body: { ok: true, status: "ok" } } };
  }
  return { _veHttp: { status: 400, body: { error: { code: outcomeName, message: outcomeName } } } };
}

function prepareStoryManifest(story, baseManifest) {
  const mergedEnv = {
    ...(baseManifest.env_vars || {}),
    ...(story.env_overrides || {}),
  };

  if (story.target_kind === "page") {
    const pageEntry = (baseManifest.routes || []).find(
      (r) =>
        (story.target_file && r.file_path.toLowerCase() === story.target_file.toLowerCase()) ||
        r.route.toLowerCase() === story.target.toLowerCase() ||
        r.file_path.toLowerCase() === story.target.toLowerCase()
    );
    if (!pageEntry) {
      return {
        errorResult: {
          scenario_id: story.id,
          component: story.title,
          outcome: story.feature,
          passed: false,
          blame: "UI_RUNTIME_DEFECT",
          duration_ms: 0,
          checks: [{ label: "resolve_page", passed: false, detail: `Page "${story.target}" nicht gefunden` }],
          observed: { route: story.target, slots: {}, error_text: null, called_effects: [], navigation_events: [], uncaught_error: null, sync_submitting: false, final_submitting: false },
          trace: [],
        },
      };
    }
    return {
      storyManifest: {
        ...baseManifest,
        default_route: pageEntry.route,
        selected_page: pageEntry,
        components: [],
        scenarios: [],
        env_vars: mergedEnv,
      },
    };
  }

  // Component story: find component in manifest.components or construct entry from target_file
  let compEntry = (baseManifest.components || []).find(
    (c) =>
      story.target_file &&
      c.name.toLowerCase() === story.target.toLowerCase() &&
      c.file_path.toLowerCase() === story.target_file.toLowerCase()
  ) || (baseManifest.components || []).find(
    (c) => c.name.toLowerCase() === story.target.toLowerCase()
  );
  if (!compEntry && story.target_file) {
    const absFile = path.join(baseManifest.root_dir, story.target_file);
    const src = fs.existsSync(absFile) ? fs.readFileSync(absFile, "utf8") : "";
    const isDefault = new RegExp(`export\\s+default\\s+(?:async\\s+)?function\\s+${story.target}\\b`).test(src);
    compEntry = {
      name: story.target,
      file_path: story.target_file,
      route: `/__component/${story.target}`,
      is_default_export: isDefault,
      props: {},
      has_contracts: true,
      inputs: [],
      detected_fetches: [],
      detected_members: [],
    };
  }
  if (!compEntry) {
    return {
      errorResult: {
        scenario_id: story.id,
        component: story.title,
        outcome: story.feature,
        passed: false,
        blame: "UI_RUNTIME_DEFECT",
        duration_ms: 0,
        checks: [{ label: "resolve_component", passed: false, detail: `Komponente "${story.target}" nicht gefunden` }],
        observed: { route: story.target, slots: {}, error_text: null, called_effects: [], navigation_events: [], uncaught_error: null, sync_submitting: false, final_submitting: false },
        trace: [],
      },
    };
  }
  const mergedProps = { ...(compEntry.props || {}) };
  if (story.props_json) {
    try {
      Object.assign(mergedProps, JSON.parse(story.props_json));
    } catch {}
  }
  compEntry = { ...compEntry, props: mergedProps };
  return {
    storyManifest: {
      ...baseManifest,
      default_route: compEntry.route,
      selected_page: null,
      components: [compEntry],
      scenarios: [],
      env_vars: mergedEnv,
    },
  };
}

function storyBundleKey(storyManifest) {
  return crypto
    .createHash("sha256")
    .update(JSON.stringify({
      default_route: storyManifest.default_route,
      selected_page: storyManifest.selected_page,
      components: storyManifest.components,
      env_vars: storyManifest.env_vars,
    }))
    .digest("hex")
    .slice(0, 16);
}

async function executeBundledStory(story, storyManifest, bundlePath) {
  const start = Date.now();
  const win = new Window({ url: "http://localhost:4173/en" });
  setupGlobals(win);
  win.document.body.innerHTML = '<div id="ve-story-root"></div>';
  const container = win.document.getElementById("ve-story-root");

  delete require.cache[bundlePath];
  const mod = require(bundlePath);
  const { runtime, root, setReactInputValue } = mod.mountSandbox(container);
  runtime.setMode("headless");
  runtime.setFlowId(`story_${story.id}`);
  runtime.reset(storyManifest.default_route);

  await sleep(100);

  const checks = [];
  for (let si = 0; si < story.steps.length; si++) {
    const step = story.steps[si];
    if (step.kind === "fill") {
      const el = findElementByTarget(win.document, step.target);
      if (!el) {
        checks.push({ label: `step ${si + 1}: fill ${step.target}`, passed: false, detail: `Feld "${step.target}" nicht im DOM gefunden` });
      } else {
        setReactInputValue(el, step.value);
      }
      await sleep(30);
    } else if (step.kind === "select") {
      const el = findElementByTarget(win.document, step.target);
      if (!el) {
        checks.push({ label: `step ${si + 1}: select ${step.target}`, passed: false, detail: `Select "${step.target}" nicht im DOM gefunden` });
      } else {
        el.value = step.value;
        el.dispatchEvent(new win.Event("change", { bubbles: true }));
      }
      await sleep(30);
    } else if (step.kind === "click") {
      const el = findElementByTarget(win.document, step.target);
      if (!el) {
        checks.push({ label: `step ${si + 1}: click "${step.target}"`, passed: false, detail: `Element "${step.target}" nicht im DOM gefunden` });
      } else {
        // If clicking a <label>, trigger linked or nested input + pointerdown for happy-dom compatibility
        const htmlFor = el.tagName === "LABEL" ? el.getAttribute("for") : null;
        const innerInput = el.tagName === "LABEL" ? el.querySelector('input[type="radio"], input[type="checkbox"]') : null;
        const targetEl = htmlFor ? (win.document.getElementById(htmlFor) || el) : (innerInput || el);
        try {
          if (win.PointerEvent) {
            targetEl.dispatchEvent(new win.PointerEvent("pointerdown", { bubbles: true, pointerType: "mouse" }));
          }
        } catch {}
        if (el.tagName === "SUMMARY" && el.parentElement?.tagName === "DETAILS") {
          const det = el.parentElement;
          const before = det.open;
          el.click();
          if (det.open === before) det.open = !before;
        } else {
          targetEl.click();
        }
      }
      await sleep(70);
    } else if (step.kind === "check") {
      const el = findElementByTarget(win.document, step.target);
      if (!el) {
        checks.push({ label: `step ${si + 1}: ${step.checked ? "check" : "uncheck"} ${step.target}`, passed: false, detail: `Checkbox "${step.target}" nicht im DOM gefunden` });
      } else {
        setCheckboxState(el, step.checked);
      }
      await sleep(40);
    } else if (step.kind === "submit") {
      const btn = win.document.querySelector('button[type="submit"]');
      const form = win.document.querySelector("form");
      if (btn && !btn.disabled) btn.click();
      else if (form) form.dispatchEvent(new win.Event("submit", { bubbles: true, cancelable: true }));
      await sleep(90);
    } else if (step.kind === "choose") {
      const payload = findOutcomePayload(storyManifest.effects, step.effect, step.outcome);
      runtime.setPreselect(step.effect, { outcome: step.outcome, payload });
      await sleep(10);
    } else if (step.kind === "set_locale") {
      runtime.setLocale(step.locale);
      await sleep(60);
    } else if (step.kind === "navigate") {
      runtime.navigate(step.route, "story");
      await sleep(60);
    } else if (step.kind === "wait_ms") {
      await sleep(Math.min(step.ms || 100, 1500));
    } else if (step.kind === "expect") {
      await sleep(40);
      const snap = runtime.getSnapshot();
      const a = step.assertion;
      if (a.check === "text") {
        const body = snap.dom.bodyText || "";
        const found = body.includes(a.text);
        const ok = a.negated ? !found : found;
        checks.push({
          label: a.negated ? `!text("${a.text}")` : `text("${a.text}")`,
          passed: ok,
          detail: ok
            ? (a.negated ? `Text "${a.text}" wie erwartet nicht sichtbar` : `Text "${a.text}" im DOM gefunden`)
            : (a.negated ? `Text "${a.text}" unerwartet sichtbar` : `Text "${a.text}" nicht gefunden (Ausschnitt: "${body.slice(0, 140)}")`),
        });
      } else if (a.check === "disabled") {
        const el = findElementByTarget(win.document, a.target);
        if (!el) {
          checks.push({ label: `${a.expected ? "disabled" : "enabled"}("${a.target}")`, passed: false, detail: `Element "${a.target}" nicht im DOM gefunden` });
        } else {
          const isDis = Boolean(el.disabled) || el.getAttribute("aria-disabled") === "true";
          const ok = isDis === a.expected;
          checks.push({
            label: `${a.expected ? "disabled" : "enabled"}("${a.target}")`,
            passed: ok,
            detail: ok
              ? `Element "${a.target}" ist wie erwartet ${isDis ? "disabled" : "enabled"}`
              : `Element "${a.target}" ist ${isDis ? "disabled" : "enabled"}, erwartet ${a.expected ? "disabled" : "enabled"}`,
          });
        }
      } else if (a.check === "visible") {
        const el = findElementByTarget(win.document, a.target);
        const isVis = Boolean(el);
        const ok = isVis === a.expected;
        checks.push({
          label: `${a.expected ? "visible" : "!visible"}("${a.target}")`,
          passed: ok,
          detail: ok
            ? `Element "${a.target}" ist wie erwartet ${isVis ? "sichtbar" : "nicht vorhanden"}`
            : `Element "${a.target}" ist ${isVis ? "sichtbar" : "nicht vorhanden"}`,
        });
      } else if (a.check === "route") {
        const ok = routesMatch(a.path, snap.route);
        checks.push({
          label: `route "${a.path}"`,
          passed: ok,
          detail: ok ? `Route ist "${snap.route}"` : `Erwartet "${a.path}", beobachtet "${snap.route}"`,
        });
      } else if (a.check === "not_found") {
        const body = snap.dom.bodyText || "";
        const ok = body.includes("HTTP 404") || body.includes("notFound()");
        checks.push({
          label: "not_found (404)",
          passed: ok,
          detail: ok ? "Deterministische 404 / notFound()-Guard-Seite aktiv" : `Kein notFound() beobachtet (DOM: "${body.slice(0, 120)}")`,
        });
      } else if (a.check === "called") {
        const wasCalled = (snap.calledEffects || []).includes(a.effect);
        const ok = a.negated ? !wasCalled : wasCalled;
        checks.push({
          label: a.negated ? `!called ${a.effect}` : `called ${a.effect}`,
          passed: ok,
          detail: ok
            ? (a.negated ? `Effekt "${a.effect}" wurde wie erwartet nicht aufgerufen` : `Effekt "${a.effect}" wurde aufgerufen`)
            : (a.negated ? `Effekt "${a.effect}" wurde unerwartet aufgerufen` : `Effekt "${a.effect}" wurde nicht aufgerufen (aufgerufen: ${JSON.stringify(snap.calledEffects)})`),
        });
      } else if (a.check === "called_with") {
        let wantedSubset = {};
        try { wantedSubset = JSON.parse(a.subset_json); } catch {}
        const calls = (runtime.calledEffectArgs || []).filter((c) => c.effectName === a.effect);
        const matched = calls.some((c) =>
          (c.args || []).some((arg) => isSubsetMatch(arg, wantedSubset) || (arg && typeof arg === "object" && "body" in arg && isSubsetMatch(arg.body, wantedSubset)))
        );
        checks.push({
          label: `called_with ${a.effect} ${a.subset_json}`,
          passed: matched,
          detail: matched
            ? `Effekt "${a.effect}" mit erwartetem Payload aufgerufen`
            : `Payload-Mismatch für "${a.effect}" (beobachtet: ${JSON.stringify(calls.map((c) => c.args)).slice(0, 180)})`,
        });
      } else if (a.check === "error") {
        const hasErr = Boolean(snap.dom.errorText);
        const ok = hasErr === a.expected;
        checks.push({
          label: a.expected ? "error visible" : "no error",
          passed: ok,
          detail: ok
            ? (hasErr ? `Fehler sichtbar: "${snap.dom.errorText}"` : "Kein Fehler sichtbar")
            : (hasErr ? `Unerwarteter Fehler: "${snap.dom.errorText}"` : "Erwartete Fehlermeldung wurde nicht angezeigt"),
        });
      }
    }
  }

  const finalSnap = runtime.getSnapshot();
  if (finalSnap.uncaughtError) {
    checks.unshift({ label: "no_uncaught_error", passed: false, detail: `Unbehandelter Fehler: ${finalSnap.uncaughtError}` });
  } else {
    checks.unshift({ label: "no_uncaught_error", passed: true, detail: "Kein unbehandelter Laufzeitfehler" });
  }

  const passed = checks.every((c) => c.passed);
  root.unmount();
  await win.happyDOM.close();

  return {
    scenario_id: story.id,
    component: story.title,
    outcome: `${story.feature} (${story.steps.length} Schritte)`,
    passed,
    blame: passed ? null : "UI_RUNTIME_DEFECT",
    duration_ms: Date.now() - start,
    checks,
    observed: {
      route: finalSnap.route,
      slots: finalSnap.dom.slots,
      error_text: finalSnap.dom.errorText,
      called_effects: finalSnap.calledEffects,
      navigation_events: finalSnap.navigationEvents,
      uncaught_error: finalSnap.uncaughtError,
      sync_submitting: false,
      final_submitting: finalSnap.dom.submitting,
    },
    trace: finalSnap.trace,
  };
}

async function runWorkerLoop() {
  parentPort.on("message", async (msg) => {
    if (msg.type === "stop") {
      parentPort.close();
      process.exit(0);
    }
    if (msg.type === "run") {
      try {
        const result = await executeBundledStory(msg.story, msg.storyManifest, msg.bundlePath);
        parentPort.postMessage({ type: "done", idx: msg.idx, result });
      } catch (err) {
        parentPort.postMessage({
          type: "done",
          idx: msg.idx,
          result: {
            scenario_id: msg.story.id,
            component: msg.story.title,
            outcome: msg.story.feature,
            passed: false,
            blame: "UI_RUNTIME_DEFECT",
            duration_ms: 0,
            checks: [{ label: "story_runtime", passed: false, detail: err?.message || String(err) }],
            observed: { route: msg.story.target, slots: {}, error_text: err?.message || String(err), called_effects: [], navigation_events: [], uncaught_error: err?.message || String(err), sync_submitting: false, final_submitting: false },
            trace: [],
          },
        });
      }
    }
  });
}

async function main() {
  const args = parseArgs(process.argv);
  const manifest = JSON.parse(fs.readFileSync(args.manifest, "utf8"));
  const cacheDir = path.resolve(args.cache);
  const bundlesRoot = path.join(cacheDir, "story_bundles");
  fs.mkdirSync(bundlesRoot, { recursive: true });

  const stories = manifest.stories || [];
  if (stories.length === 0) {
    console.log(
      JSON.stringify({
        driver: "user-story-driver",
        total_branches: 0,
        passed_branches: 0,
        failed_branches: 0,
        passed: true,
        results: [],
      })
    );
    return;
  }

  const results = new Array(stories.length);
  const runnableTasks = [];
  const uniqueBuilds = new Map();
  let completedCount = 0;

  for (let i = 0; i < stories.length; i++) {
    const prep = prepareStoryManifest(stories[i], manifest);
    if (prep.errorResult) {
      results[i] = prep.errorResult;
      completedCount++;
      emitProgress(args.streamProgress, {
        phase: "stories",
        done: completedCount,
        total: stories.length,
        result: prep.errorResult,
      });
      continue;
    }
    const key = storyBundleKey(prep.storyManifest);
    const outDir = path.join(bundlesRoot, key);
    if (!uniqueBuilds.has(key)) {
      uniqueBuilds.set(key, { key, outDir, storyManifest: prep.storyManifest });
    }
    runnableTasks.push({
      idx: i,
      story: stories[i],
      storyManifest: prep.storyManifest,
      bundleKey: key,
      bundlePath: path.join(outDir, "sandbox-headless.cjs"),
    });
  }

  // Phase 1: Build unique headless bundles in parallel (with metafile caching -> 0ms on warm runs!)
  const buildQueue = Array.from(uniqueBuilds.values());
  const buildErrors = new Map();
  const buildConcurrency = Math.min(args.concurrency, Math.max(1, buildQueue.length));
  await Promise.all(
    Array.from({ length: buildConcurrency }, async () => {
      while (buildQueue.length > 0) {
        const item = buildQueue.shift();
        if (!item) break;
        try {
          await buildBundle({
            manifest: item.storyManifest,
            outDir: item.outDir,
            headlessOnly: true,
          });
        } catch (err) {
          buildErrors.set(item.key, err?.message || String(err));
        }
      }
    })
  );

  const readyQueue = [];
  for (const task of runnableTasks) {
    if (buildErrors.has(task.bundleKey)) {
      const msg = buildErrors.get(task.bundleKey);
      const errRes = {
        scenario_id: task.story.id,
        component: task.story.title,
        outcome: task.story.feature,
        passed: false,
        blame: "UI_RUNTIME_DEFECT",
        duration_ms: 0,
        checks: [{ label: "bundle_story", passed: false, detail: `Bundle-Build fehlgeschlagen: ${msg}` }],
        observed: { route: task.story.target, slots: {}, error_text: msg, called_effects: [], navigation_events: [], uncaught_error: msg, sync_submitting: false, final_submitting: false },
        trace: [],
      };
      results[task.idx] = errRes;
      completedCount++;
      emitProgress(args.streamProgress, {
        phase: "stories",
        done: completedCount,
        total: stories.length,
        result: errRes,
      });
    } else {
      readyQueue.push(task);
    }
  }

  // Phase 2: Execute stories in parallel isolated worker_threads (each with its own happy-dom Window)
  if (readyQueue.length > 0) {
    const workerCount = Math.min(args.concurrency, readyQueue.length);
    await new Promise((resolveAll, rejectAll) => {
      let activeWorkers = workerCount;
      let nextCursor = 0;

      for (let w = 0; w < workerCount; w++) {
        const worker = new Worker(__filename, { workerData: { role: "story-worker" } });
        const dispatchNext = () => {
          if (nextCursor < readyQueue.length) {
            const task = readyQueue[nextCursor++];
            worker.postMessage({
              type: "run",
              idx: task.idx,
              story: task.story,
              storyManifest: task.storyManifest,
              bundlePath: task.bundlePath,
            });
          } else {
            worker.postMessage({ type: "stop" });
          }
        };

        worker.on("message", (msg) => {
          if (msg.type === "done") {
            results[msg.idx] = msg.result;
            completedCount++;
            emitProgress(args.streamProgress, {
              phase: "stories",
              done: completedCount,
              total: stories.length,
              result: msg.result,
            });
            dispatchNext();
          }
        });
        worker.on("error", (err) => rejectAll(err));
        worker.on("exit", () => {
          activeWorkers--;
          if (activeWorkers === 0) resolveAll();
        });
        dispatchNext();
      }
    });
  }

  const passedCount = results.filter((r) => r && r.passed).length;
  console.log(
    JSON.stringify({
      driver: "user-story-driver",
      total_branches: results.length,
      passed_branches: passedCount,
      failed_branches: results.length - passedCount,
      passed: passedCount === results.length,
      results,
    })
  );
}

if (!isMainThread && workerData?.role === "story-worker") {
  runWorkerLoop().catch((err) => {
    console.error(err?.stack || String(err));
    process.exit(1);
  });
} else {
  main().catch((err) => {
    console.error(err?.stack || String(err));
    process.exit(1);
  });
}
