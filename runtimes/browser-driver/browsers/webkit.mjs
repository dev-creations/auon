import fs from "node:fs";

function findExactWebKitExe(pw) {
  try {
    const def = pw.webkit.executablePath();
    if (def && fs.existsSync(def)) return def;
  } catch {}
  return null;
}

export const webkitAdapter = {
  id: "webkit",
  name: "WebKit (Safari)",
  engine: "WebKit / JavaScriptCore",
  supportsScreencast: false,
  installHint: "npx --prefix runtimes/browser-driver playwright-core install webkit",

  probe(pw) {
    const exe = findExactWebKitExe(pw);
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
    const exe = findExactWebKitExe(pw);
    if (!exe) {
      throw new Error(
        `Kompatibles Playwright WebKit (Safari)-Binary nicht installiert (erwartet: ${pw.webkit.executablePath()}). Installiere es mit: ${this.installHint}`
      );
    }
    const browser = await pw.webkit.launch({
      headless: !headed,
      executablePath: exe,
      timeout: 25000,
    });
    return {
      browser,
      id: this.id,
      shortName: this.name,
      label: `WebKit (Safari) ${browser.version()}`,
      supportsScreencast: false,
    };
  },
};
