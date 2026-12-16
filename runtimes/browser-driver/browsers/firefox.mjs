import fs from "node:fs";

function findExactFirefoxExe(pw) {
  try {
    const def = pw.firefox.executablePath();
    if (def && fs.existsSync(def)) return def;
  } catch {}
  return null;
}

export const firefoxAdapter = {
  id: "firefox",
  name: "Firefox",
  engine: "Gecko / SpiderMonkey",
  supportsScreencast: false,
  installHint: "npx --prefix runtimes/browser-driver playwright-core install firefox",

  probe(pw) {
    const exe = findExactFirefoxExe(pw);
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
    const exe = findExactFirefoxExe(pw);
    if (!exe) {
      throw new Error(
        `Kompatibles Playwright Firefox-Binary nicht installiert (erwartet: ${pw.firefox.executablePath()}). Installiere es mit: ${this.installHint}`
      );
    }
    const browser = await pw.firefox.launch({
      headless: !headed,
      executablePath: exe,
      timeout: 25000,
    });
    return {
      browser,
      id: this.id,
      shortName: this.name,
      label: `Firefox ${browser.version()}`,
      supportsScreencast: false,
    };
  },
};
