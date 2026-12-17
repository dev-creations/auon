
import React, { useState, useEffect, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";
import "\\\\?\\F:\\verification-engine\\playground\\nextjs-register\\src\\app\\globals.css";
import Page_0 from "\\\\?\\F:\\verification-engine\\playground\\nextjs-register\\src\\app\\dashboard\\page.tsx";
import Page_1 from "\\\\?\\F:\\verification-engine\\playground\\nextjs-register\\src\\app\\page.tsx";
import Page_2 from "\\\\?\\F:\\verification-engine\\playground\\nextjs-register\\src\\app\\register\\page.tsx";

const MANIFEST = {"project_name":"nextjs-register","root_dir":"\\\\?\\F:\\verification-engine\\playground\\nextjs-register","default_route":"/register","stylesheets":["src/app/globals.css"],"routes":[{"route":"/dashboard","file_path":"src/app/dashboard/page.tsx","component_name":"DashboardPage"},{"route":"/","file_path":"src/app/page.tsx","component_name":"HomePage"},{"route":"/register","file_path":"src/app/register/page.tsx","component_name":"RegisterPage"}],"effects":[{"function_name":"registerUser","module_path":"src/lib/auth.ts","discriminant":"kind","within_ms":2000,"outcomes":[{"name":"ok","fields":[{"name":"userId","ty":"string","symbolic_value":"«ok.userId»"}],"symbolic_payload":{"kind":"ok","userId":"«ok.userId»"}},{"name":"weak_password","fields":[{"name":"reason","ty":"string","symbolic_value":"«weak_password.reason»"}],"symbolic_payload":{"kind":"weak_password","reason":"«weak_password.reason»"}},{"name":"email_taken","fields":[],"symbolic_payload":{"kind":"email_taken"}},{"name":"network_error","fields":[],"symbolic_payload":{"kind":"network_error"}}]}],"scenarios":[{"id":"RegisterForm::submit::ok","component":"RegisterForm","route":"/register","trigger":"submit","outcome":"ok","target_effect":"registerUser","inputs":{"email":"ada@example.com","password":"ValidPass!99"},"injected_outcome":"ok","injected_payload":{"kind":"ok","userId":"«ok.userId»"},"expectations":[{"kind":"route","path":"/dashboard"}]},{"id":"RegisterForm::submit::weak_password","component":"RegisterForm","route":"/register","trigger":"submit","outcome":"weak_password","target_effect":"registerUser","inputs":{"email":"ada@example.com","password":"ValidPass!99"},"injected_outcome":"weak_password","injected_payload":{"kind":"weak_password","reason":"«weak_password.reason»"},"expectations":[{"kind":"show_slot","slot":"error","contains_field":"reason"}]},{"id":"RegisterForm::submit::email_taken","component":"RegisterForm","route":"/register","trigger":"submit","outcome":"email_taken","target_effect":"registerUser","inputs":{"email":"ada@example.com","password":"ValidPass!99"},"injected_outcome":"email_taken","injected_payload":{"kind":"email_taken"},"expectations":[{"kind":"show_slot","slot":"error","contains_field":null}]},{"id":"RegisterForm::submit::network_error","component":"RegisterForm","route":"/register","trigger":"submit","outcome":"network_error","target_effect":"registerUser","inputs":{"email":"ada@example.com","password":"ValidPass!99"},"injected_outcome":"network_error","injected_payload":{"kind":"network_error"},"expectations":[{"kind":"show_slot","slot":"error","contains_field":null}]},{"id":"RegisterForm::submit::invalid_email","component":"RegisterForm","route":"/register","trigger":"submit","outcome":"invalid (email)","target_effect":"registerUser","inputs":{"email":"ungueltige-email","password":"ValidPass!99"},"injected_outcome":null,"injected_payload":null,"expectations":[{"kind":"show_slot","slot":"error","contains_field":null},{"kind":"not_called","function":"registerUser"}]},{"id":"RegisterForm::submit::invalid_password","component":"RegisterForm","route":"/register","trigger":"submit","outcome":"invalid (password)","target_effect":"registerUser","inputs":{"email":"ada@example.com","password":"xxxxx"},"injected_outcome":null,"injected_payload":null,"expectations":[{"kind":"show_slot","slot":"error","contains_field":null},{"kind":"not_called","function":"registerUser"}]}]};

const ROUTE_COMPONENTS = {
  "/dashboard": Page_0,
  "/": Page_1,
  "/register": Page_2
};

function parseHref(href) {
  const raw = String(href || "/");
  const idx = raw.indexOf("?");
  if (idx === -1) return { pathname: raw, search: "" };
  return { pathname: raw.slice(0, idx) || "/", search: raw.slice(idx) };
}

class DeterministicRuntime {
  constructor() {
    this.manifest = MANIFEST;
    this.mode = "pause"; // "pause" | "preselect" | "headless"
    this.preselected = {}; // { [effectName]: { outcome, payload, throwError? } }
    this.oneShot = {}; // { [effectName]: { outcome, payload, throwError? } }
    this.pendingIntercept = null;
    this.listeners = new Set();
    this.routeHistory = [parseHref(MANIFEST.default_route || "/")];
    this.resetEpoch = 0;
    this.trace = [];
    this.calledEffects = [];
    this.navigationEvents = [];
    this.uncaughtError = null;
    this.t0 = Date.now();
    this.onEvent = null;
  }

  subscribe = (fn) => {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  };

  notify() {
    for (const fn of this.listeners) fn();
    if (this.onEvent) this.onEvent({ type: "state", snapshot: this.getSnapshot() });
    if (typeof window !== "undefined" && window.parent && window.parent !== window) {
      window.parent.postMessage({ source: "ve-sandbox", type: "state", snapshot: this.getSnapshot() }, "*");
    }
  }

  useRouteState() {
    return useSyncExternalStore(
      this.subscribe,
      () => this.routeHistory[this.routeHistory.length - 1],
      () => this.routeHistory[this.routeHistory.length - 1]
    );
  }

  emitTrace(phase, kind, message, data = null) {
    const entry = {
      atMs: Date.now() - this.t0,
      phase,
      kind,
      message,
      data,
    };
    this.trace.push(entry);
    this.notify();
  }

  navigate(href, via = "push") {
    const parsed = parseHref(href);
    if (via === "replace") {
      this.routeHistory = [...this.routeHistory.slice(0, -1), parsed];
    } else {
      this.routeHistory = [...this.routeHistory, parsed];
    }
    this.navigationEvents.push(parsed.pathname);
    this.emitTrace("async", "route", `${via} -> ${parsed.pathname}${parsed.search}`, parsed);
  }

  back() {
    if (this.routeHistory.length > 1) {
      this.routeHistory = this.routeHistory.slice(0, -1);
      const cur = this.routeHistory[this.routeHistory.length - 1];
      this.emitTrace("sync", "route", `back -> ${cur.pathname}`, cur);
    }
  }

  setMode(mode) {
    this.mode = mode;
    this.notify();
  }

  setPreselect(effectName, selection) {
    this.preselected[effectName] = selection;
    this.notify();
  }

  setOneShot(effectName, selection) {
    this.oneShot[effectName] = selection;
  }

  reset(route = MANIFEST.default_route || "/") {
    if (this.pendingIntercept) {
      this.pendingIntercept = null;
    }
    this.oneShot = {};
    this.routeHistory = [parseHref(route)];
    this.resetEpoch += 1;
    this.trace = [];
    this.calledEffects = [];
    this.navigationEvents = [];
    this.uncaughtError = null;
    this.t0 = Date.now();
    this.emitTrace("sync", "reset", `Zustand zurückgesetzt auf ${route}`);
  }

  invokeEffect(effectName, args) {
    this.calledEffects.push(effectName);
    const safeArgs = args.map((a, idx) =>
      idx === 1 && typeof a === "string" && /auth|register|login|pass/i.test(effectName)
        ? `"${"•".repeat(Math.min(a.length, 10))}"`
        : JSON.stringify(a)
    );
    this.emitTrace("sync", "effect", `Aufruf ${effectName}(${safeArgs.join(", ")})`, { effectName });

    const effDef = this.manifest.effects.find((e) => e.function_name === effectName);
    const oneShotSel = this.oneShot[effectName];
    if (oneShotSel) {
      delete this.oneShot[effectName];
    }
    const chosen = oneShotSel || this.preselected[effectName];

    if (oneShotSel || this.mode === "preselect" || this.mode === "headless") {
      return new Promise((resolve, reject) => {
        // Yield one microtask/tick so React visibly commits the sync loading state first!
        setTimeout(() => {
          const sel = chosen || (effDef?.outcomes?.[0]
            ? { outcome: effDef.outcomes[0].name, payload: effDef.outcomes[0].symbolic_payload }
            : { outcome: "ok", payload: { kind: "ok" } });

          if (sel.throwError) {
            this.emitTrace("async", "branch", `Branch injiziert: throw Error("${sel.throwError}")`, sel);
            reject(new Error(sel.throwError));
            return;
          }
          this.emitTrace("async", "branch", `Branch injiziert: ${effectName} -> ${sel.outcome}`, sel.payload);
          resolve(structuredClone(sel.payload));
        }, this.mode === "headless" ? 5 : 40);
      });
    }

    // Pause-on-Call mode: wait for human to pick a branch in the Workbench!
    return new Promise((resolve, reject) => {
      const id = `call_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
      this.pendingIntercept = {
        id,
        effectName,
        args,
        outcomes: effDef ? effDef.outcomes : [],
        resolve: (outcomeName, payload) => {
          this.pendingIntercept = null;
          this.emitTrace("async", "branch", `Branch gewählt: ${effectName} -> ${outcomeName}`, payload);
          resolve(structuredClone(payload));
        },
        reject: (message) => {
          this.pendingIntercept = null;
          this.emitTrace("async", "branch", `Exception gewählt: throw Error("${message}")`, { error: message });
          reject(new Error(message));
        },
      };
      this.emitTrace("sync", "intercept", `Pausiert an Effect-Grenze ${effectName} — warte auf Branch-Auswahl`);
      this.notify();
    });
  }

  resolvePending(outcomeName, payload, throwError = null) {
    if (!this.pendingIntercept) return false;
    const p = this.pendingIntercept;
    if (throwError) {
      p.reject(throwError);
    } else {
      p.resolve(outcomeName, payload);
    }
    return true;
  }

  observeDom() {
    if (typeof document === "undefined") {
      return { route: this.routeHistory[this.routeHistory.length - 1].pathname, slots: {}, errorText: null, submitting: false };
    }
    const slots = {};
    const alertEl = document.querySelector('[role="alert"], [data-slot="error"]');
    const errorText = alertEl ? alertEl.textContent?.trim() || null : null;
    if (errorText) slots.error = errorText;
    for (const el of document.querySelectorAll("[data-slot]")) {
      const name = el.getAttribute("data-slot");
      if (name) slots[name] = el.textContent?.trim() || "";
    }
    const submitBtn = document.querySelector('button[type="submit"]');
    const submitting = Boolean(submitBtn && submitBtn.disabled);
    return {
      route: this.routeHistory[this.routeHistory.length - 1].pathname,
      search: this.routeHistory[this.routeHistory.length - 1].search,
      slots,
      errorText,
      submitting,
    };
  }

  getSnapshot() {
    const cur = this.routeHistory[this.routeHistory.length - 1];
    const dom = this.observeDom();
    return {
      mode: this.mode,
      route: cur.pathname,
      search: cur.search,
      resetEpoch: this.resetEpoch,
      calledEffects: [...this.calledEffects],
      navigationEvents: [...this.navigationEvents],
      uncaughtError: this.uncaughtError,
      dom,
      trace: [...this.trace],
      pendingIntercept: this.pendingIntercept
        ? {
            id: this.pendingIntercept.id,
            effectName: this.pendingIntercept.effectName,
            args: this.pendingIntercept.args,
            outcomes: this.pendingIntercept.outcomes,
          }
        : null,
    };
  }
}

class SandboxErrorBoundary extends React.Component {
  constructor(props) {
    super(props);
    this.state = { error: null };
  }
  static getDerivedStateFromError(error) {
    return { error };
  }
  componentDidCatch(error) {
    const msg = error?.message || String(error);
    globalThis.__VE_RUNTIME__.uncaughtError = msg;
    globalThis.__VE_RUNTIME__.emitTrace("async", "error", `Uncaught React Error: ${msg}`);
  }
  render() {
    if (this.state.error) {
      return React.createElement(
        "div",
        { role: "alert", style: { padding: "24px", margin: "24px", background: "#fef2f2", border: "1px solid #ef4444", borderRadius: "8px", fontFamily: "monospace" } },
        React.createElement("strong", null, "UNCAUGHT COMPONENT ERROR"),
        React.createElement("pre", { style: { marginTop: "8px", whiteSpace: "pre-wrap" } }, String(this.state.error?.message || this.state.error))
      );
    }
    return this.props.children;
  }
}

function DeterministicAppShell() {
  const rt = globalThis.__VE_RUNTIME__;
  const [snap, setSnap] = useState(() => rt.getSnapshot());

  useEffect(() => {
    const unsub = rt.subscribe(() => setSnap(rt.getSnapshot()));
    return unsub;
  }, [rt]);

  useEffect(() => {
    if (typeof document === "undefined" || typeof MutationObserver === "undefined") return;
    const obs = new MutationObserver(() => {
      if (typeof window !== "undefined" && window.parent && window.parent !== window) {
        window.parent.postMessage({ source: "ve-sandbox", type: "state", snapshot: rt.getSnapshot() }, "*");
      }
    });
    obs.observe(document.body, { childList: true, subtree: true, attributes: true, characterData: true });
    return () => obs.disconnect();
  }, [rt]);

  const PageComp = ROUTE_COMPONENTS[snap.route];
  return React.createElement(
    SandboxErrorBoundary,
    { key: snap.resetEpoch },
    PageComp
      ? React.createElement(PageComp)
      : React.createElement(
          "main",
          { style: { padding: "40px", fontFamily: "system-ui" } },
          React.createElement("h2", null, `Simulierte Ziel-Route: ${snap.route}`),
          React.createElement("p", null, "Für diese Route existiert noch keine Next.js Page-Komponente.")
        )
  );
}

function setReactInputValue(el, value) {
  const proto = el.tagName === "TEXTAREA"
    ? window.HTMLTextAreaElement.prototype
    : window.HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
  if (setter) setter.call(el, value);
  else el.value = value;
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}

export function mountSandbox(container) {
  const runtime = new DeterministicRuntime();
  globalThis.__VE_RUNTIME__ = runtime;
  const root = createRoot(container);
  root.render(React.createElement(DeterministicAppShell));

  if (typeof window !== "undefined") {
    window.addEventListener("message", (event) => {
      const msg = event.data;
      if (!msg || msg.target !== "ve-sandbox") return;
      if (msg.cmd === "set_mode") runtime.setMode(msg.mode);
      else if (msg.cmd === "set_preselect") runtime.setPreselect(msg.effectName, msg.selection);
      else if (msg.cmd === "set_oneshot") runtime.setOneShot(msg.effectName, msg.selection);
      else if (msg.cmd === "resolve_pending") runtime.resolvePending(msg.outcome, msg.payload, msg.throwError || null);
      else if (msg.cmd === "navigate") runtime.navigate(msg.route, "workbench");
      else if (msg.cmd === "reset") runtime.reset(msg.route || MANIFEST.default_route || "/");
      else if (msg.cmd === "fill_and_submit") {
        if (msg.inputs) {
          for (const [name, val] of Object.entries(msg.inputs)) {
            const el = document.querySelector(`input[name="${name}"], textarea[name="${name}"]`);
            if (el) setReactInputValue(el, val);
          }
        }
        setTimeout(() => {
          const form = document.querySelector("form");
          const btn = document.querySelector('button[type="submit"]');
          if (btn && !btn.disabled) btn.click();
          else if (form) form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        }, 25);
      } else if (msg.cmd === "request_state") {
        runtime.notify();
      }
    });
  }

  return { runtime, root, setReactInputValue };
}

// Auto-mount in browser sandbox iframe
if (typeof document !== "undefined") {
  const mountEl = document.getElementById("ve-sandbox-root");
  if (mountEl) {
    const { runtime } = mountSandbox(mountEl);
    setTimeout(() => runtime.notify(), 50);
  }
}
