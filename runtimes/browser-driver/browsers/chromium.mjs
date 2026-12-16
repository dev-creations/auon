import fs from "node:fs";
import os from "node:os";
import path from "node:path";

function findChromiumExe(pw) {
  try {
    const def = pw.chromium.executablePath();
    if (def && fs.existsSync(def)) return def;
  } catch {}

  const localAppData = process.env.LOCALAPPDATA || path.join(os.homedir(), "AppData", "Local");
  const pwCache = path.join(localAppData, "ms-playwright");
  if (fs.existsSync(pwCache)) {
    for (const dir of fs.readdirSync(pwCache).sort().reverse()) {
      if (dir.startsWith("chromium-") || dir.startsWith("chromium_headless_shell-")) {
        for (const sub of [
          path.join(pwCache, dir, "chrome-win64", "chrome.exe"),
          path.join(pwCache, dir, "chrome-win", "chrome.exe"),
          path.join(pwCache, dir, "chrome-headless-shell-win64", "chrome-headless-shell.exe"),
          path.join(pwCache, dir, "chrome-linux", "chrome"),
          path.join(pwCache, dir, "chrome-mac", "Chromium.app", "Contents", "MacOS", "Chromium"),
        ]) {
          if (fs.existsSync(sub)) return sub;
        }
      }
    }
  }
  for (const sysExe of [
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
  ]) {
    if (fs.existsSync(sysExe)) return sysExe;
  }
  return null;
}

export const chromiumAdapter = {
  id: "chromium",
  name: "Chromium",
  engine: "Blink / V8",
  supportsScreencast: true,
  installHint: "npx playwright install chromium",

  probe(pw) {
    const exe = findChromiumExe(pw);
    return {
      id: this.id,
      name: this.name,
      engine: this.engine,
      available: Boolean(exe),
      executable_path: exe,
      supports_screencast: this.supportsScreencast,
      install_hint: this.installHint,
    };
  },

  async launch(pw, { headed = false } = {}) {
    try {
      const browser = await pw.chromium.launch({ headless: !headed });
      return { browser, id: this.id, shortName: this.name, label: `Chromium ${browser.version()}`, supportsScreencast: true };
    } catch (primaryErr) {
      const exe = findChromiumExe(pw);
      if (exe) {
        const browser = await pw.chromium.launch({ headless: !headed, executablePath: exe });
        return {
          browser,
          id: this.id,
          shortName: this.name,
          label: `Chromium ${browser.version()} (${path.basename(exe)})`,
          supportsScreencast: true,
        };
      }
      for (const channel of ["chrome", "msedge"]) {
        try {
          const browser = await pw.chromium.launch({ headless: !headed, channel });
          return { browser, id: this.id, shortName: this.name, label: `${channel} ${browser.version()}`, supportsScreencast: true };
        } catch {}
      }
      throw primaryErr;
    }
  },
};
