// The page's build: four HTML shells (one profile's page, the user selector, the login and the local settings) into
// dist/, every script and style under dist/static/, served at /static/ by the server. `npm run dev` serves the page with
// the shells' values filled in and /api passed on to a running server (MAACPFS_DEV_API, default
// http://127.0.0.1:7100), /local/api to the same server, for trying the page out.

import {svelte} from "@sveltejs/vite-plugin-svelte";
import {readFileSync} from "node:fs";
import {fileURLToPath} from "node:url";
import type {Plugin} from "vite";
import {defineConfig} from "vitest/config";

const root = fileURLToPath(new URL(".", import.meta.url));
const VIEWS = ["farm", "battle", "niuza", "settings"];
const SHELLS = ["index", "selector", "login", "local"];
const API = process.env.MAACPFS_DEV_API || "http://127.0.0.1:7100";

// The catalog's strings each shell gets, as the server picks them (crates/maacpfs/src/server/page.rs).
const SHELL_STRINGS: Record<string, (key: string) => boolean> = {
  selector: (key) => key.startsWith("selector.") || key.startsWith("timers.") || key === "msg.network_error",
  login: (key) => key.startsWith("login.") || key === "msg.network_error",
  local: (key) => key.startsWith("local.") || key.startsWith("login.") || key === "msg.network_error",
};

// Only for `vite` (serve): what the server writes into the shells, so the page runs without it.
function devShell(): Plugin {
  const lang = process.env.MAACPFS_DEV_LANG === "en" ? "en" : "zh";
  const escape = (text: string) => text.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  return {
    name: "maacpfs-dev-shell",
    apply: "serve",
    transformIndexHtml: {
      order: "pre",
      handler(html, context) {
        const path = (context.originalUrl || "/").split("?")[0];
        const view = VIEWS.find((name) => path === `/${name}`) || "farm";
        const shell = SHELLS.find((name) => context.path === `/${name}.html`) || "index";
        const strings: Record<string, string> = JSON.parse(readFileSync(new URL(`../crates/maacpfs/catalog/i18n/${lang}.json`, import.meta.url), "utf8"));
        const picked = Object.fromEntries(Object.entries(strings).filter(([key]) => (SHELL_STRINGS[shell] || SHELL_STRINGS.selector)(key)));
        const titles: Record<string, string> = {login: "login.title", local: "local.title", selector: "selector.title"};
        const values: Record<string, string> = {
          HTML_LANG: lang === "zh" ? "zh-CN" : "en",
          LANG: lang,
          THEME: "system",
          COLOR_SCHEME: "light dark",
          TITLE: escape(titles[shell] && strings[titles[shell]] ? `${strings[titles[shell]]} · MaaCPFS` : "MaaCPFS"),
          VIEW: view,
          NAME: "",
          PREFIX: "",
          MULTI: "true",
          VERSION: "",
          INSTANCES: escape("[]"),
          STRINGS: escape(JSON.stringify(picked)),
          CAN_ADD: "true",
          NEXT: "/",
        };
        return html.replace(/__MAACPFS_([A-Z_]+?)__/g, (match, key) => values[key] ?? match);
      },
    },
  };
}

export default defineConfig({
  root,
  base: "/",
  plugins: [svelte(), devShell()],
  build: {
    outDir: "dist",
    assetsDir: "static",
    emptyOutDir: true,
    target: "es2022",
    // The polyfill is for browsers without modulepreload; every browser that runs this page has it.
    modulePreload: {polyfill: false},
    rollupOptions: {
      input: {
        index: fileURLToPath(new URL("index.html", import.meta.url)),
        selector: fileURLToPath(new URL("selector.html", import.meta.url)),
        login: fileURLToPath(new URL("login.html", import.meta.url)),
        local: fileURLToPath(new URL("local.html", import.meta.url)),
      },
      // The entries keep their names (index, selector, login, local); what they share is in `shared` chunks, the one
      // stylesheet is `app`.
      output: {
        entryFileNames: "static/[name]-[hash].js",
        chunkFileNames: "static/shared-[hash].js",
        assetFileNames: (asset) => ((asset.names || []).some((name) => name.endsWith(".css")) ? "static/app-[hash][extname]" : "static/[name]-[hash][extname]"),
      },
    },
  },
  server: {
    host: "127.0.0.1",
    port: Number(process.env.MAACPFS_DEV_PORT || 7180),
    strictPort: true,
    proxy: {
      "/api": {target: API, changeOrigin: true},
      // The local settings' API is the server's own, never a profile's: its origin, without a prefix.
      "/local/api": {target: new URL(API).origin, changeOrigin: true},
    },
  },
  test: {
    include: ["tests/**/*.test.ts"],
    environment: "node",
  },
});
