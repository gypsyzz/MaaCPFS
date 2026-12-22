// Every URL of a profile's page goes through src/lib/prefix.ts (DESIGN 12.5): /<slug> in front of the profile's own
// path. Also the storage key of a setting that belongs to one profile, and a scan of the front end for requests that
// would leave the prefix.

import {test} from "vitest";

import {PREFIX, at, cleanPrefix, storageKey, within} from "../src/lib/prefix";
import assert from "./assert";

// The page's source, as text: every module and component.
const SOURCES = import.meta.glob("../src/**/*.{ts,svelte}", {query: "?raw", eager: true, import: "default"}) as Record<string, string>;

test("only /<slug> is a prefix; anything else in the page counts as none", () => {
  for (const value of ["/second", "/main", "/a", "/0-x_y", `/${"a".repeat(32)}`]) assert.equal(cleanPrefix(value), value);
  for (const value of ["", "/", "second", "/Second", "/second/", "/second/x", "//x", "/-x", `/${"a".repeat(33)}`, '/x"', "/x y", null, undefined, 5]) assert.equal(cleanPrefix(value), "", String(value));
  assert.equal(PREFIX, "", "no document in the tests: no prefix");
});

test("URLs with and without a prefix", () => {
  assert.equal(at("/api/state", ""), "/api/state");
  assert.equal(at("/api/state", "/second"), "/second/api/state");
  assert.equal(at("/api/log/stream?after=3&boot=x", "/second"), "/second/api/log/stream?after=3&boot=x");
  assert.equal(at("/api/screenshot.png?ts=1", "/main"), "/main/api/screenshot.png?ts=1");
  assert.equal(at("/api/state"), "/api/state", "the page's own prefix by default");
  assert.equal(within("/second/settings", "/second"), "/settings");
  assert.equal(within("/second", "/second"), "/");
  assert.equal(within("/secondary/x", "/second"), "/secondary/x");
  assert.equal(within("/farm", ""), "/farm");
});

test("storage keys: per profile under a prefix, the plain name without one", () => {
  assert.equal(storageKey("maa-webui.screenshot", ""), "maa-webui.screenshot");
  assert.equal(storageKey("maa-webui.screenshot", "/second"), "maa-webui.screenshot@second");
  assert.notEqual(storageKey("maa-webui.screenshot", "/second"), storageKey("maa-webui.screenshot", "/main"));
});

test("the front end asks for nothing outside the prefix", () => {
  const names = Object.keys(SOURCES);
  assert.ok(names.length > 20, "the sources were found");
  const found: string[] = [];
  const requesting = new Set<string>();
  for (const [path, text] of Object.entries(SOURCES)) {
    const name = path.replace(/^\.\.\/src\//, "");
    // Every fetch and EventSource takes its URL from at(); paths for get/put/post go through lib/api.ts, which adds it.
    for (const match of text.matchAll(/\b(fetch|new EventSource)\(([^)]*)/g)) {
      requesting.add(name);
      if (!match[2].startsWith("at(")) found.push(`${name}: ${match[0]}`);
    }
    // Every localStorage key comes from storageKey().
    for (const match of text.matchAll(/localStorage\.(?:getItem|setItem|removeItem)\(([^,)]*)/g)) {
      if (match[1].trim() !== "STORAGE_KEY") found.push(`${name}: ${match[0]}`);
    }
    for (const match of text.matchAll(/const STORAGE_KEY = (.*);/g)) {
      if (!match[1].startsWith("storageKey(")) found.push(`${name}: ${match[0]}`);
    }
    // The one exception: the local settings keep the app's token for their tab (SPEC 6), in their entry alone.
    const storage = name === "local.ts" ? /document\.cookie|indexedDB|localStorage/ : /sessionStorage|document\.cookie|indexedDB/;
    if (storage.test(text)) found.push(`${name}: other browser storage`);
  }
  assert.deepEqual(found, []);
  // The API, the event stream and the screenshot, nothing else.
  assert.ok(requesting.has("lib/api.ts"), "lib/api.ts");
  assert.ok(requesting.has("lib/log.ts"), "lib/log.ts");
  assert.deepEqual([...requesting].filter((name) => !["lib/api.ts", "lib/log.ts", "components/ShotPanel.svelte"].includes(name)), []);
});
