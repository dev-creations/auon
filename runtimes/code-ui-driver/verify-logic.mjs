import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import * as esbuild from "esbuild";

const require = createRequire(import.meta.url);

function parseArgs(argv) {
  const args = {};
  for (let i = 2; i < argv.length; i++) {
    if (argv[i] === "--manifest") args.manifest = argv[++i];
    else if (argv[i] === "--cache") args.cache = argv[++i];
  }
  if (!args.manifest || !args.cache) {
    throw new Error("Usage: node verify-logic.mjs --manifest <path> --cache <dir>");
  }
  return args;
}

function stripJsonComments(str) {
  let out = "";
  let inString = false;
  for (let i = 0; i < str.length; i++) {
    const ch = str[i];
    if (inString) {
      out += ch;
      if (ch === "\\" && i + 1 < str.length) out += str[++i];
      else if (ch === '"') inString = false;
      continue;
    }
    if (ch === '"') { inString = true; out += ch; continue; }
    if (ch === "/" && str[i + 1] === "/") { while (i < str.length && str[i] !== "\n") i++; out += "\n"; continue; }
    if (ch === "/" && str[i + 1] === "*") { i += 2; while (i + 1 < str.length && !(str[i] === "*" && str[i + 1] === "/")) i++; i++; continue; }
    out += ch;
  }
  return out;
}

function loadTsconfigPaths(projectRoot) {
  const p = path.join(projectRoot, "tsconfig.json");
  if (!fs.existsSync(p)) return {};
  try {
    return JSON.parse(stripJsonComments(fs.readFileSync(p, "utf8")))?.compilerOptions?.paths ?? {};
  } catch {
    return {};
  }
}

function resolveWithExt(base) {
  for (const ext of ["", ".ts", ".tsx", ".js", ".mjs", "/index.ts", "/index.tsx", "/index.js"]) {
    const c = base + ext;
    if (fs.existsSync(c) && fs.statSync(c).isFile()) return c;
  }
  return null;
}

function deepEqual(a, b) {
  if (a === b) return true;
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) {
    return a.length === b.length && a.every((v, i) => deepEqual(v, b[i]));
  }
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  return ka.every((k) => Object.prototype.hasOwnProperty.call(b, k) && deepEqual(a[k], b[k]));
}

async function main() {
  const args = parseArgs(process.argv);
  const manifest = JSON.parse(fs.readFileSync(args.manifest, "utf8"));
  const cacheDir = path.resolve(args.cache);
  fs.mkdirSync(cacheDir, { recursive: true });

  const cases = manifest.logic_cases || [];
  if (cases.length === 0) {
    console.log(
      JSON.stringify({
        driver: "business-logic-driver",
        total_branches: 0,
        passed_branches: 0,
        failed_branches: 0,
        passed: true,
        results: [],
      })
    );
    return;
  }

  const projectRoot = path.resolve(manifest.root_dir);
  const tsconfigPaths = loadTsconfigPaths(projectRoot);

  // Group cases by module_path so each TS module is bundled once
  const byModule = new Map();
  for (const c of cases) {
    if (!byModule.has(c.module_path)) byModule.set(c.module_path, []);
    byModule.get(c.module_path).push(c);
  }

  const aliasPlugin = {
    name: "ve-logic-alias",
    setup(build) {
      build.onResolve({ filter: /.*/ }, (a) => {
        for (const [pat, targets] of Object.entries(tsconfigPaths)) {
          if (pat.endsWith("/*") && Array.isArray(targets) && targets.length > 0) {
            const prefix = pat.slice(0, -1);
            if (a.path.startsWith(prefix)) {
              const rest = a.path.slice(prefix.length);
              for (const t of targets) {
                const found = resolveWithExt(path.resolve(projectRoot, t.replace(/^\.\//, "").replace(/\*$/, ""), rest));
                if (found) return { path: found };
              }
            }
          }
        }
        return null;
      });
    },
  };

  const results = [];
  let modIdx = 0;

  for (const [relMod, modCases] of byModule.entries()) {
    modIdx += 1;
    const absMod = path.resolve(projectRoot, relMod);
    const outFile = path.join(cacheDir, `logic_mod_${modIdx}.cjs`);

    try {
      await esbuild.build({
        entryPoints: [absMod],
        bundle: true,
        platform: "node",
        format: "cjs",
        outfile: outFile,
        plugins: [aliasPlugin],
        logLevel: "silent",
      });
    } catch (buildErr) {
      for (const lc of modCases) {
        results.push({
          scenario_id: `${lc.function_name}::${lc.case_name}`,
          component: lc.function_name,
          outcome: lc.case_name,
          passed: false,
          blame: "RUNTIME_BUG",
          duration_ms: 0,
          checks: [
            {
              label: "bundle_module",
              passed: false,
              detail: `Modul ${relMod} konnte nicht kompiliert werden: ${buildErr.message}`,
            },
          ],
          observed: {
            route: relMod,
            slots: {},
            error_text: buildErr.message,
            called_effects: [],
            navigation_events: [],
            uncaught_error: buildErr.message,
            sync_submitting: false,
            final_submitting: false,
          },
          trace: [],
        });
      }
      continue;
    }

    delete require.cache[outFile];
    const modExports = require(outFile);

    for (const lc of modCases) {
      const start = Date.now();
      const fn = modExports[lc.function_name] || modExports.default;
      const checks = [];
      let passed = false;
      let errText = null;

      if (typeof fn !== "function") {
        errText = `Funktion "${lc.function_name}" nicht in ${relMod} exportiert`;
        checks.push({ label: "export_exists", passed: false, detail: errText });
      } else {
        let parsedArgs = [];
        try {
          parsedArgs = JSON.parse(lc.args_json);
        } catch (e) {
          errText = `Ungültige @case-Argumente (${lc.args_json}): ${e.message}`;
          checks.push({ label: "parse_args", passed: false, detail: errText });
        }

        if (!errText) {
          if (lc.expected_throws !== null && lc.expected_throws !== undefined) {
            try {
              const res = await fn(...parsedArgs);
              errText = `Erwartete Exception "${lc.expected_throws}", erhielt aber ${JSON.stringify(res)}`;
              checks.push({ label: `throws "${lc.expected_throws}"`, passed: false, detail: errText });
            } catch (thrown) {
              const msg = thrown?.message || String(thrown);
              const ok = !lc.expected_throws || msg.includes(lc.expected_throws);
              passed = ok;
              checks.push({
                label: `throws "${lc.expected_throws}"`,
                passed: ok,
                detail: ok ? `Exception korrekt geworfen: "${msg}"` : `Unerwartete Exception: "${msg}"`,
              });
              if (!ok) errText = msg;
            }
          } else {
            let expectedVal;
            try {
              expectedVal = JSON.parse(lc.expected_json);
            } catch (e) {
              errText = `Ungültiger @case-Erwartungswert (${lc.expected_json}): ${e.message}`;
              checks.push({ label: "parse_expected", passed: false, detail: errText });
            }
            if (!errText) {
              try {
                const actualVal = await fn(...parsedArgs);
                const ok = deepEqual(actualVal, expectedVal);
                passed = ok;
                checks.push({
                  label: `${lc.function_name}(${lc.args_json.slice(1, -1)}) === ${lc.expected_json}`,
                  passed: ok,
                  detail: ok
                    ? `Ergebnis exakt korrekt: ${JSON.stringify(actualVal)}`
                    : `Erwartet ${JSON.stringify(expectedVal)}, erhalten ${JSON.stringify(actualVal)}`,
                });
                if (!ok) errText = `Expected ${JSON.stringify(expectedVal)}, got ${JSON.stringify(actualVal)}`;
              } catch (thrown) {
                errText = thrown?.message || String(thrown);
                checks.push({
                  label: "no_uncaught_error",
                  passed: false,
                  detail: `Unerwartete Exception: ${errText}`,
                });
              }
            }
          }
        }
      }

      results.push({
        scenario_id: `${lc.function_name}::${lc.case_name}`,
        component: lc.function_name,
        outcome: lc.case_name,
        passed,
        blame: passed ? null : "RUNTIME_BUG",
        duration_ms: Date.now() - start,
        checks,
        observed: {
          route: relMod,
          slots: {},
          error_text: errText,
          called_effects: [],
          navigation_events: [],
          uncaught_error: errText,
          sync_submitting: false,
          final_submitting: false,
        },
        trace: [],
      });
    }
  }

  const passedCount = results.filter((r) => r.passed).length;
  console.log(
    JSON.stringify({
      driver: "business-logic-driver",
      total_branches: results.length,
      passed_branches: passedCount,
      failed_branches: results.length - passedCount,
      passed: passedCount === results.length,
      results,
    })
  );
}

main().catch((err) => {
  console.error(err?.stack || String(err));
  process.exit(1);
});
