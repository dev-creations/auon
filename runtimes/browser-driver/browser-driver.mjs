import fs from "node:fs";
import os from "node:os";
import readline from "node:readline";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const require = createRequire(import.meta.url);

function parseArgs(argv) {
  const args = {};
  for (let i = 2; i < argv.length; i++) {
    if (argv[i] === "--project") args.project = argv[++i];
    else if (argv[i] === "--channel") args.channel = argv[++i];
  }
  return args;
}

const CLI_ARGS = parseArgs(process.argv);

function loadPlaywright() {
  const candidates = [
    path.join(__dirname, "node_modules", "playwright-core"),
    path.join(__dirname, "node_modules", "playwright"),
  ];
  if (CLI_ARGS.project) {
    candidates.push(
      path.join(CLI_ARGS.project, "node_modules", "playwright-core"),
      path.join(CLI_ARGS.project, "node_modules", "@playwright", "test")
    );
  }
  for (const c of candidates) {
    try {
      const mod = require(c);
      if (mod?.chromium) return mod;
    } catch {
      // try next candidate
    }
  }
  throw new Error(
    "Playwright (`playwright-core`) nicht gefunden. Bitte `npm install` in `runtimes/browser-driver` ausführen."
  );
}

let browser = null;
let context = null;
let page = null;
let currentBaseUrl = "http://127.0.0.1:3000";
let currentFlowId = "flow_browser";
let uncaughtErrors = [];
let calledEffects = [];
let navigationEvents = [];

function findFallbackChromiumExe() {
  const candidates = [];
  const localAppData = process.env.LOCALAPPDATA || path.join(os.homedir(), "AppData", "Local");
  const pwCache = path.join(localAppData, "ms-playwright");
  if (fs.existsSync(pwCache)) {
    for (const dir of fs.readdirSync(pwCache).sort().reverse()) {
      if (dir.startsWith("chromium")) {
        for (const sub of [
          path.join(pwCache, dir, "chrome-win64", "chrome.exe"),
          path.join(pwCache, dir, "chrome-win", "chrome.exe"),
          path.join(pwCache, dir, "chrome-headless-shell-win64", "chrome-headless-shell.exe"),
        ]) {
          if (fs.existsSync(sub)) candidates.push(sub);
        }
      }
    }
  }
  return candidates[0] || null;
}

async function ensureBrowser() {
  if (browser) return browser;
  const pw = loadPlaywright();
  const launchOpts = { headless: true };
  if (CLI_ARGS.channel) launchOpts.channel = CLI_ARGS.channel;
  try {
    browser = await pw.chromium.launch(launchOpts);
    return browser;
  } catch (primaryErr) {
    const exe = findFallbackChromiumExe();
    if (exe) {
      browser = await pw.chromium.launch({ headless: true, executablePath: exe });
      return browser;
    }
    for (const channel of ["msedge", "chrome"]) {
      try {
        browser = await pw.chromium.launch({ headless: true, channel });
        return browser;
      } catch {
        // try next
      }
    }
    throw primaryErr;
  }
}

async function handleReset(params) {
  const b = await ensureBrowser();
  if (context) {
    await context.close().catch(() => {});
  }
  context = await b.newContext({ viewport: { width: 1280, height: 800 } });
  page = await context.newPage();

  currentBaseUrl = (params.base_url || currentBaseUrl).replace(/\/+$/, "");
  currentFlowId = params.flow_id || "flow_browser";
  uncaughtErrors = [];
  calledEffects = [];
  navigationEvents = [];

  page.on("pageerror", (err) => {
    uncaughtErrors.push(err?.message || String(err));
  });
  page.on("framenavigated", (frame) => {
    if (frame === page.mainFrame()) {
      try {
        navigationEvents.push(new URL(frame.url()).pathname);
      } catch {
        navigationEvents.push(frame.url());
      }
    }
  });
  page.on("request", (req) => {
    try {
      const pathname = new URL(req.url()).pathname;
      if (pathname.startsWith("/api/")) {
        calledEffects.push(`${req.method().toUpperCase()} ${pathname}`);
      }
    } catch {
      // ignore non-standard urls
    }
  });

  const route = String(params.route || "/").replace(/\[(\w+)\]/g, "en");
  const targetUrl = route.startsWith("http") ? route : `${currentBaseUrl}${route}`;
  await page.goto(targetUrl, { waitUntil: "domcontentloaded", timeout: 15000 });
  return { ok: true, url: page.url() };
}

async function handlePerform(params) {
  if (!page) throw new Error("Browser nicht initialisiert — zuerst `driver.reset` aufrufen");
  const scenario = params.scenario || {};
  const t0 = Date.now();
  const trace = [];

  // Optional deterministic API route interception when scenario specifies a Fetch payload
  if (scenario.target_effect && scenario.injected_payload && scenario.injected_payload._veHttp) {
    const httpSpec = scenario.injected_payload._veHttp;
    const parts = String(scenario.target_effect).split(" ");
    const targetPath = parts.length === 2 ? parts[1] : parts[0];
    if (targetPath.startsWith("/")) {
      await page.route(`**${targetPath}*`, async (route) => {
        if (httpSpec.networkError) {
          await route.abort("failed");
        } else {
          await route.fulfill({
            status: httpSpec.status ?? 200,
            contentType: "application/json",
            body: JSON.stringify(httpSpec.body ?? {}),
          });
        }
      });
    }
  }

  for (const [name, value] of Object.entries(scenario.inputs || {})) {
    const loc = page.locator(
      `input[name="${name}"], textarea[name="${name}"], [data-testid*="${name}"]`
    ).first();
    if ((await loc.count()) > 0) {
      await loc.fill(String(value));
      trace.push({
        flow_id: currentFlowId,
        at_ms: Date.now() - t0,
        phase: "sync",
        kind: "input",
        message: `Eingabe ${name}`,
        data: null,
      });
    }
  }

  const submitBtn = page.locator('button[type="submit"]').first();
  if ((await submitBtn.count()) > 0) {
    await submitBtn.click();
  } else {
    const form = page.locator("form").first();
    if ((await form.count()) > 0) {
      await form.evaluate((f) => f.requestSubmit());
    }
  }

  trace.push({
    flow_id: currentFlowId,
    at_ms: Date.now() - t0,
    phase: "sync",
    kind: "action",
    message: `Trigger ${scenario.trigger || "submit"} ausgeführt`,
    data: null,
  });

  // Wait briefly for network / navigation / React DOM commit
  await page.waitForLoadState("networkidle", { timeout: 2000 }).catch(() => {});
  await page.waitForTimeout(180);

  return { ok: true, duration_ms: Date.now() - t0, trace };
}

async function handleObserve() {
  if (!page) throw new Error("Browser nicht initialisiert");
  const currentUrl = page.url();
  let pathname = "/";
  try {
    pathname = new URL(currentUrl).pathname;
  } catch {
    pathname = currentUrl;
  }

  const dom = await page.evaluate(() => {
    const slots = {};
    const alerts = Array.from(
      document.querySelectorAll('[role="alert"], [data-slot="alert"], [data-slot="error"]')
    );
    const errorTexts = alerts.map((el) => el.textContent?.trim()).filter(Boolean);
    const errorText = errorTexts.length > 0 ? errorTexts.join(" | ") : null;
    if (errorText) slots.error = errorText;
    for (const el of document.querySelectorAll("[data-slot]")) {
      const name = el.getAttribute("data-slot");
      if (name) slots[name] = el.textContent?.trim() || "";
    }
    const submitBtn = document.querySelector('button[type="submit"]');
    const submitting = Boolean(submitBtn && submitBtn.disabled);
    const bodyText = (document.body?.innerText || document.body?.textContent || "")
      .replace(/\s+/g, " ")
      .trim();
    return { slots, errorText, submitting, bodyText };
  });

  return {
    route: pathname,
    sync_submitting: false,
    final_submitting: dom.submitting,
    error_text: dom.errorText,
    body_text: dom.bodyText,
    slots: dom.slots,
    called_effects: [...calledEffects],
    navigation_events: [...navigationEvents],
    uncaught_error: uncaughtErrors.length > 0 ? uncaughtErrors.join("; ") : null,
  };
}

async function handleShutdown() {
  if (context) await context.close().catch(() => {});
  if (browser) await browser.close().catch(() => {});
  browser = null;
  context = null;
  page = null;
  return { ok: true };
}

async function dispatch(req) {
  const { id, method, params = {} } = req;
  try {
    let result;
    switch (method) {
      case "driver.capabilities":
        result = {
          protocol_version: "ve-driver-v1",
          driver_name: "playwright-browser-driver",
          active: true,
          branch_control: true,
          passive_trace: false,
        };
        break;
      case "driver.reset":
        result = await handleReset(params);
        break;
      case "driver.perform":
        result = await handlePerform(params);
        break;
      case "driver.observe":
        result = await handleObserve();
        break;
      case "driver.list_branches":
        result = { branches: [] };
        break;
      case "driver.shutdown":
        result = await handleShutdown();
        break;
      default:
        return {
          jsonrpc: "2.0",
          id,
          error: { code: -32601, message: `Unbekannte Methode: ${method}` },
        };
    }
    return { jsonrpc: "2.0", id, result };
  } catch (err) {
    return {
      jsonrpc: "2.0",
      id,
      error: { code: -32000, message: err?.message || String(err) },
    };
  }
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on("line", async (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  let req;
  try {
    req = JSON.parse(trimmed);
  } catch (err) {
    process.stdout.write(
      JSON.stringify({ jsonrpc: "2.0", id: 0, error: { code: -32700, message: String(err) } }) + "\n"
    );
    return;
  }
  const resp = await dispatch(req);
  process.stdout.write(JSON.stringify(resp) + "\n");
  if (req.method === "driver.shutdown") {
    process.exit(0);
  }
});
