import { mkdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import type { TauriCapabilities, TauriServiceOptions } from "@wdio/tauri-service";
import { configDir, testSettings, writeCommands, writeSettings } from "./config-files.ts";

// Built by `npm run build:e2e`, with the WebDriver server (the `e2e` feature)
const app = path.resolve(import.meta.dirname, "../src-tauri/target/e2e/debug/dynio");

// The service starts the app once, before any spec runs, and every spec drives that one app. It
// gets a config folder of its own, so it never reads or changes yours. Each worker loads this
// file again, so the folder is made once, here in the launcher, and handed down in the
// environment. The settings are read when the app starts. Each spec writes the commands it
// needs; until then there's one that does nothing.
if (!process.env.DYNIO_E2E_HOME) {
    const home = mkdtempSync(path.join(tmpdir(), "dynio-e2e-"));
    mkdirSync(configDir(home), { recursive: true });
    writeSettings(home, testSettings);
    writeCommands(home, {
        idle: { command: "true", placeholderText: "idle", modeConfig: { mode: "llm", displayOptions: {} } },
    });
    process.env.DYNIO_E2E_HOME = home;
}
const home = process.env.DYNIO_E2E_HOME;

const capability: TauriCapabilities = {
    browserName: "tauri",
    "tauri:options": { application: app },
};

const serviceOptions: TauriServiceOptions = {
    env: { XDG_CONFIG_HOME: home },
};

export const config: WebdriverIO.Config = {
    runner: "local",
    specs: ["./specs/**/*.e2e.ts"],
    // One app, so one spec at a time
    maxInstances: 1,
    capabilities: [capability],
    services: [["@wdio/tauri-service", serviceOptions]],
    framework: "mocha",
    mochaOpts: { ui: "bdd", timeout: 60_000 },
    reporters: ["spec"],
    logLevel: "warn",
    waitforTimeout: 10_000,
    // dynio has one window. Choosing it explicitly stops the service from checking which window
    // has focus before every command: it asks through `window.__TAURI__`, which dynio doesn't
    // expose, and waits five seconds for it each time.
    before: async (_capabilities, _specs, browser) => {
        await browser.switchToWindow("main");
    },
};
