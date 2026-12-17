// playground/nextjs-register/.ve-cache/_ve_entry.jsx
import React5, { useState as useState2, useEffect as useEffect2, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";

// ve-next-shim:next/link
import React from "react";
function rt() {
  return globalThis.__VE_RUNTIME__;
}
function Link({ href, children, onClick, ...rest }) {
  const target = typeof href === "string" ? href : href?.pathname ?? "/";
  return React.createElement(
    "a",
    {
      ...rest,
      href: target,
      onClick: (e) => {
        if (onClick) onClick(e);
        if (!e.defaultPrevented) {
          e.preventDefault();
          rt().navigate(target, "link");
        }
      }
    },
    children
  );
}

// ve-next-shim:next/navigation
import React2 from "react";
function rt2() {
  return globalThis.__VE_RUNTIME__;
}
function useRouter() {
  return {
    push(href) {
      rt2().navigate(href, "push");
    },
    replace(href) {
      rt2().navigate(href, "replace");
    },
    back() {
      rt2().back();
    },
    forward() {
    },
    refresh() {
      rt2().emitTrace("sync", "router", "router.refresh()");
    },
    prefetch() {
      return Promise.resolve();
    }
  };
}
function useSearchParams() {
  const { search } = rt2().useRouteState();
  return new URLSearchParams(search);
}

// //?/F:/verification-engine/playground/nextjs-register/src/app/dashboard/page.tsx
import { jsx, jsxs } from "react/jsx-runtime";
function DashboardPage() {
  const params = useSearchParams();
  const userId = params.get("user") ?? "unbekannt";
  return /* @__PURE__ */ jsx("main", { className: "reg-shell", children: /* @__PURE__ */ jsxs("section", { className: "reg-card", children: [
    /* @__PURE__ */ jsx("div", { className: "reg-eyebrow", children: "DASHBOARD \xB7 AUTHENTICATED" }),
    /* @__PURE__ */ jsx("h1", { className: "reg-title", children: "Willkommen!" }),
    /* @__PURE__ */ jsx("p", { className: "reg-subtitle", children: "Die Registrierung war erfolgreich. Aktive Benutzer-ID:" }),
    /* @__PURE__ */ jsx("div", { className: "reg-badge", "data-slot": "user-id", children: userId }),
    /* @__PURE__ */ jsx("div", { style: { marginTop: "20px" }, children: /* @__PURE__ */ jsx(Link, { href: "/register", className: "reg-link", children: "\u2190 Zur\xFCck zur Registrierung" }) })
  ] }) });
}

// //?/F:/verification-engine/playground/nextjs-register/src/app/page.tsx
import { useEffect } from "react";
import { jsx as jsx2, jsxs as jsxs2 } from "react/jsx-runtime";
function HomePage() {
  const router = useRouter();
  useEffect(() => {
    router.replace("/register");
  }, [router]);
  return /* @__PURE__ */ jsx2("main", { className: "reg-shell", children: /* @__PURE__ */ jsxs2("section", { className: "reg-card", children: [
    /* @__PURE__ */ jsx2("p", { className: "reg-subtitle", children: "Weiterleitung zur Registrierung\u2026" }),
    /* @__PURE__ */ jsx2(Link, { href: "/register", className: "reg-link", children: "Jetzt zu /register wechseln" })
  ] }) });
}

// //?/F:/verification-engine/playground/nextjs-register/src/app/register/RegisterForm.tsx
import { useState } from "react";

// ve-effect-boundary://?/F:/verification-engine/playground/nextjs-register/src/lib/auth
function rt3() {
  return globalThis.__VE_RUNTIME__;
}
async function registerUser(...args) {
  return await rt3().invokeEffect("registerUser", args);
}

// //?/F:/verification-engine/playground/nextjs-register/src/app/register/RegisterForm.tsx
import { jsx as jsx3, jsxs as jsxs3 } from "react/jsx-runtime";
function isValidEmail(value) {
  return /^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(value.trim());
}
function RegisterForm() {
  const router = useRouter();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState(null);
  const [submitting, setSubmitting] = useState(false);
  async function handleSubmit(event) {
    event.preventDefault();
    if (submitting) return;
    if (!isValidEmail(email)) {
      setError("Bitte eine g\xFCltige E-Mail-Adresse eingeben.");
      return;
    }
    if (password.length < 8) {
      setError("Das Passwort muss mindestens 8 Zeichen lang sein.");
      return;
    }
    setError(null);
    setSubmitting(true);
    try {
      const result = await registerUser(email.trim(), password);
      switch (result.kind) {
        case "ok":
          router.push(`/dashboard?user=${encodeURIComponent(result.userId)}`);
          break;
        case "weak_password":
          setError(`Passwort zu schwach: ${result.reason}`);
          break;
        case "email_taken":
          setError("Diese E-Mail-Adresse ist bereits registriert.");
          break;
        case "network_error":
          setError("Verbindung zum Server fehlgeschlagen. Bitte erneut versuchen.");
          break;
      }
    } catch (err) {
      const message = err instanceof Error ? err.message : "Unbekannter Fehler bei der Registrierung.";
      setError(message);
    } finally {
      setSubmitting(false);
    }
  }
  return /* @__PURE__ */ jsxs3("section", { className: "reg-card", "aria-labelledby": "register-heading", children: [
    /* @__PURE__ */ jsx3("div", { className: "reg-eyebrow", children: "ACME WORKSPACE \xB7 ACCOUNT" }),
    /* @__PURE__ */ jsx3("h1", { id: "register-heading", className: "reg-title", children: "Konto erstellen" }),
    /* @__PURE__ */ jsx3("p", { className: "reg-subtitle", children: "Gib deine E-Mail und ein sicheres Passwort ein, um fortzufahren." }),
    /* @__PURE__ */ jsxs3("form", { onSubmit: handleSubmit, className: "reg-form", noValidate: true, children: [
      /* @__PURE__ */ jsxs3("div", { className: "reg-field", children: [
        /* @__PURE__ */ jsx3("label", { htmlFor: "email", className: "reg-label", children: "E-Mail-Adresse" }),
        /* @__PURE__ */ jsx3(
          "input",
          {
            id: "email",
            name: "email",
            type: "email",
            autoComplete: "email",
            required: true,
            placeholder: "ada@example.com",
            value: email,
            onChange: (e) => setEmail(e.target.value),
            "aria-invalid": error !== null && !isValidEmail(email),
            className: "reg-input"
          }
        )
      ] }),
      /* @__PURE__ */ jsxs3("div", { className: "reg-field", children: [
        /* @__PURE__ */ jsx3("label", { htmlFor: "password", className: "reg-label", children: "Passwort" }),
        /* @__PURE__ */ jsx3(
          "input",
          {
            id: "password",
            name: "password",
            type: "password",
            autoComplete: "new-password",
            required: true,
            minLength: 8,
            placeholder: "Mindestens 8 Zeichen",
            value: password,
            onChange: (e) => setPassword(e.target.value),
            "aria-invalid": error !== null && password.length < 8,
            className: "reg-input"
          }
        )
      ] }),
      error && /* @__PURE__ */ jsx3("div", { role: "alert", "data-slot": "error", className: "reg-error", children: error }),
      /* @__PURE__ */ jsx3(
        "button",
        {
          type: "submit",
          disabled: submitting,
          className: "reg-submit",
          children: submitting ? "Wird registriert\u2026" : "Registrieren"
        }
      )
    ] })
  ] });
}

// //?/F:/verification-engine/playground/nextjs-register/src/app/register/page.tsx
import { jsx as jsx4 } from "react/jsx-runtime";
function RegisterPage() {
  return /* @__PURE__ */ jsx4("main", { className: "reg-shell", children: /* @__PURE__ */ jsx4(RegisterForm, {}) });
}

// playground/nextjs-register/.ve-cache/_ve_entry.jsx
var MANIFEST = { "project_name": "nextjs-register", "root_dir": "\\\\?\\F:\\verification-engine\\playground\\nextjs-register", "default_route": "/register", "stylesheets": ["src/app/globals.css"], "routes": [{ "route": "/dashboard", "file_path": "src/app/dashboard/page.tsx", "component_name": "DashboardPage" }, { "route": "/", "file_path": "src/app/page.tsx", "component_name": "HomePage" }, { "route": "/register", "file_path": "src/app/register/page.tsx", "component_name": "RegisterPage" }], "effects": [{ "function_name": "registerUser", "module_path": "src/lib/auth.ts", "discriminant": "kind", "within_ms": 2e3, "outcomes": [{ "name": "ok", "fields": [{ "name": "userId", "ty": "string", "symbolic_value": "\xABok.userId\xBB" }], "symbolic_payload": { "kind": "ok", "userId": "\xABok.userId\xBB" } }, { "name": "weak_password", "fields": [{ "name": "reason", "ty": "string", "symbolic_value": "\xABweak_password.reason\xBB" }], "symbolic_payload": { "kind": "weak_password", "reason": "\xABweak_password.reason\xBB" } }, { "name": "email_taken", "fields": [], "symbolic_payload": { "kind": "email_taken" } }, { "name": "network_error", "fields": [], "symbolic_payload": { "kind": "network_error" } }] }], "scenarios": [{ "id": "RegisterForm::submit::ok", "component": "RegisterForm", "route": "/register", "trigger": "submit", "outcome": "ok", "target_effect": "registerUser", "inputs": { "email": "ada@example.com", "password": "ValidPass!99" }, "injected_outcome": "ok", "injected_payload": { "kind": "ok", "userId": "\xABok.userId\xBB" }, "expectations": [{ "kind": "route", "path": "/dashboard" }] }, { "id": "RegisterForm::submit::weak_password", "component": "RegisterForm", "route": "/register", "trigger": "submit", "outcome": "weak_password", "target_effect": "registerUser", "inputs": { "email": "ada@example.com", "password": "ValidPass!99" }, "injected_outcome": "weak_password", "injected_payload": { "kind": "weak_password", "reason": "\xABweak_password.reason\xBB" }, "expectations": [{ "kind": "show_slot", "slot": "error", "contains_field": "reason" }] }, { "id": "RegisterForm::submit::email_taken", "component": "RegisterForm", "route": "/register", "trigger": "submit", "outcome": "email_taken", "target_effect": "registerUser", "inputs": { "email": "ada@example.com", "password": "ValidPass!99" }, "injected_outcome": "email_taken", "injected_payload": { "kind": "email_taken" }, "expectations": [{ "kind": "show_slot", "slot": "error", "contains_field": null }] }, { "id": "RegisterForm::submit::network_error", "component": "RegisterForm", "route": "/register", "trigger": "submit", "outcome": "network_error", "target_effect": "registerUser", "inputs": { "email": "ada@example.com", "password": "ValidPass!99" }, "injected_outcome": "network_error", "injected_payload": { "kind": "network_error" }, "expectations": [{ "kind": "show_slot", "slot": "error", "contains_field": null }] }, { "id": "RegisterForm::submit::invalid_email", "component": "RegisterForm", "route": "/register", "trigger": "submit", "outcome": "invalid (email)", "target_effect": "registerUser", "inputs": { "email": "ungueltige-email", "password": "ValidPass!99" }, "injected_outcome": null, "injected_payload": null, "expectations": [{ "kind": "show_slot", "slot": "error", "contains_field": null }, { "kind": "not_called", "function": "registerUser" }] }, { "id": "RegisterForm::submit::invalid_password", "component": "RegisterForm", "route": "/register", "trigger": "submit", "outcome": "invalid (password)", "target_effect": "registerUser", "inputs": { "email": "ada@example.com", "password": "xxxxx" }, "injected_outcome": null, "injected_payload": null, "expectations": [{ "kind": "show_slot", "slot": "error", "contains_field": null }, { "kind": "not_called", "function": "registerUser" }] }] };
var ROUTE_COMPONENTS = {
  "/dashboard": DashboardPage,
  "/": HomePage,
  "/register": RegisterPage
};
function parseHref(href) {
  const raw = String(href || "/");
  const idx = raw.indexOf("?");
  if (idx === -1) return { pathname: raw, search: "" };
  return { pathname: raw.slice(0, idx) || "/", search: raw.slice(idx) };
}
var DeterministicRuntime = class {
  constructor() {
    this.manifest = MANIFEST;
    this.mode = "pause";
    this.preselected = {};
    this.pendingIntercept = null;
    this.listeners = /* @__PURE__ */ new Set();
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
      data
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
  reset(route = MANIFEST.default_route || "/") {
    if (this.pendingIntercept) {
      this.pendingIntercept = null;
    }
    this.routeHistory = [parseHref(route)];
    this.resetEpoch += 1;
    this.trace = [];
    this.calledEffects = [];
    this.navigationEvents = [];
    this.uncaughtError = null;
    this.t0 = Date.now();
    this.emitTrace("sync", "reset", `Zustand zur\xFCckgesetzt auf ${route}`);
  }
  invokeEffect(effectName, args) {
    this.calledEffects.push(effectName);
    this.emitTrace("sync", "effect", `Aufruf ${effectName}(${args.map((a) => JSON.stringify(a)).join(", ")})`, { effectName, args });
    const effDef = this.manifest.effects.find((e) => e.function_name === effectName);
    const chosen = this.preselected[effectName];
    if (this.mode === "preselect" || this.mode === "headless") {
      return new Promise((resolve, reject) => {
        setTimeout(() => {
          const sel = chosen || (effDef?.outcomes?.[0] ? { outcome: effDef.outcomes[0].name, payload: effDef.outcomes[0].symbolic_payload } : { outcome: "ok", payload: { kind: "ok" } });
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
    return new Promise((resolve, reject) => {
      const id = `call_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
      this.pendingIntercept = {
        id,
        effectName,
        args,
        outcomes: effDef ? effDef.outcomes : [],
        resolve: (outcomeName, payload) => {
          this.pendingIntercept = null;
          this.emitTrace("async", "branch", `Branch gew\xE4hlt: ${effectName} -> ${outcomeName}`, payload);
          resolve(structuredClone(payload));
        },
        reject: (message) => {
          this.pendingIntercept = null;
          this.emitTrace("async", "branch", `Exception gew\xE4hlt: throw Error("${message}")`, { error: message });
          reject(new Error(message));
        }
      };
      this.emitTrace("sync", "intercept", `Pausiert an Effect-Grenze ${effectName} \u2014 warte auf Branch-Auswahl`);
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
      submitting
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
      pendingIntercept: this.pendingIntercept ? {
        id: this.pendingIntercept.id,
        effectName: this.pendingIntercept.effectName,
        args: this.pendingIntercept.args,
        outcomes: this.pendingIntercept.outcomes
      } : null
    };
  }
};
var SandboxErrorBoundary = class extends React5.Component {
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
      return React5.createElement(
        "div",
        { role: "alert", style: { padding: "24px", margin: "24px", background: "#fef2f2", border: "1px solid #ef4444", borderRadius: "8px", fontFamily: "monospace" } },
        React5.createElement("strong", null, "UNCAUGHT COMPONENT ERROR"),
        React5.createElement("pre", { style: { marginTop: "8px", whiteSpace: "pre-wrap" } }, String(this.state.error?.message || this.state.error))
      );
    }
    return this.props.children;
  }
};
function DeterministicAppShell() {
  const rt4 = globalThis.__VE_RUNTIME__;
  const [snap, setSnap] = useState2(() => rt4.getSnapshot());
  useEffect2(() => {
    const unsub = rt4.subscribe(() => setSnap(rt4.getSnapshot()));
    return unsub;
  }, [rt4]);
  useEffect2(() => {
    if (typeof document === "undefined" || typeof MutationObserver === "undefined") return;
    const obs = new MutationObserver(() => {
      if (typeof window !== "undefined" && window.parent && window.parent !== window) {
        window.parent.postMessage({ source: "ve-sandbox", type: "state", snapshot: rt4.getSnapshot() }, "*");
      }
    });
    obs.observe(document.body, { childList: true, subtree: true, attributes: true, characterData: true });
    return () => obs.disconnect();
  }, [rt4]);
  const PageComp = ROUTE_COMPONENTS[snap.route];
  return React5.createElement(
    SandboxErrorBoundary,
    { key: snap.resetEpoch },
    PageComp ? React5.createElement(PageComp) : React5.createElement(
      "main",
      { style: { padding: "40px", fontFamily: "system-ui" } },
      React5.createElement("h2", null, `Simulierte Ziel-Route: ${snap.route}`),
      React5.createElement("p", null, "F\xFCr diese Route existiert noch keine Next.js Page-Komponente.")
    )
  );
}
function setReactInputValue(el, value) {
  const proto = el.tagName === "TEXTAREA" ? window.HTMLTextAreaElement.prototype : window.HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
  if (setter) setter.call(el, value);
  else el.value = value;
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}
function mountSandbox(container) {
  const runtime = new DeterministicRuntime();
  globalThis.__VE_RUNTIME__ = runtime;
  const root = createRoot(container);
  root.render(React5.createElement(DeterministicAppShell));
  if (typeof window !== "undefined") {
    window.addEventListener("message", (event) => {
      const msg = event.data;
      if (!msg || msg.target !== "ve-sandbox") return;
      if (msg.cmd === "set_mode") runtime.setMode(msg.mode);
      else if (msg.cmd === "set_preselect") runtime.setPreselect(msg.effectName, msg.selection);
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
if (typeof document !== "undefined") {
  const mountEl = document.getElementById("ve-sandbox-root");
  if (mountEl) {
    const { runtime } = mountSandbox(mountEl);
    setTimeout(() => runtime.notify(), 50);
  }
}
export {
  mountSandbox
};
