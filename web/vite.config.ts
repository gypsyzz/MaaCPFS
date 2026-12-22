// The page's build: two HTML shells (one profile's page and the user selector) into dist/, every script and style under
// dist/static/, served at /static/ by the server. `npm run dev` serves the page with the shells' values filled in and
// /api passed on to a running server (MAACPFS_DEV_API, default http://127.0.0.1:7100), for trying the page out.

import {svelte} from "@sveltejs/vite-plugin-svelte";
import {readFileSync} from "node:fs";
import {fileURLToPath} from "node:url";
import type {Plugin} from "vite";
import {defineConfig} from "vitest/config";

const root = fileURLToPath(new URL(".", import.meta.url));
const VIEWS = ["farm", "battle", "niuza", "settings"];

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
        const strings = JSON.parse(readFileSync(new URL(`../crates/maacpfs/catalog/i18n/${lang}.json`, import.meta.url), "utf8"));
        const selectorStrings = Object.fromEntries(Object.entries(strings).filter(([key]) => key.startsWith("selector.") || key.startsWith("timers.") || key === "msg.network_error"));
        const values: Record<string, string> = {
          HTML_LANG: lang === "zh" ? "zh-CN" : "en",
          LANG: lang,
          THEME: "system",
          COLOR_SCHEME: "light dark",
          TITLE: "MAA WebUI",
          VIEW: view,
          NAME: "",
          PREFIX: "",
          VERSION: "",
          INSTANCES: escape("[]"),
          STRINGS: escape(JSON.stringify(selectorStrings)),
          CAN_ADD: "true",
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
      },
      // The entries keep their names (index, selector); what both use is `shared`, the one stylesheet `app`.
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
    proxy: {"/api": {target: process.env.MAACPFS_DEV_API || "http://127.0.0.1:7100", changeOrigin: true}},
  },
  test: {
    include: ["tests/**/*.test.ts"],
    environment: "node",
  },
});
