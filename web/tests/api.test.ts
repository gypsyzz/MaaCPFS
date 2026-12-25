// The page's HTTP client (src/lib/api.ts) and the request rules of DESIGN 8: every request but GET and HEAD carries the
// page's own header, a body goes as JSON, an error answer becomes an ApiError with the server's text, field and body.

import {afterEach, test, vi} from "vitest";

import {ApiError, OWN_HEADER, errorText, get, post} from "../src/lib/api";
import {initI18n} from "../src/lib/i18n.svelte";
import assert from "./assert";
import {strings} from "./catalog";

interface Asked {
  path: string;
  init: RequestInit & {headers: Record<string, string>};
}

function serve(status: number, body: string | null): Asked[] {
  const asked: Asked[] = [];
  vi.stubGlobal("fetch", async (path: string, init: Asked["init"]) => {
    asked.push({path, init});
    return new Response(body, {status, headers: {"Content-Type": "application/json"}});
  });
  return asked;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

test("GET asks without the own header and without a body; the answer is the parsed JSON", async () => {
  const asked = serve(200, JSON.stringify({rev: "1", tasks: []}));
  assert.deepEqual(await get("/api/queue"), {rev: "1", tasks: []});
  assert.equal(asked[0].path, "/api/queue", "no prefix in the tests");
  assert.equal(asked[0].init.method, "GET");
  assert.deepEqual(asked[0].init.headers, {});
  assert.equal(asked[0].init.body, undefined);
  assert.equal(asked[0].init.cache, "no-store");
});

test("a POST carries X-MAA-WebUI: 1, and JSON with Content-Type when it has a body", async () => {
  assert.equal(OWN_HEADER, "X-MAA-WebUI");
  const asked = serve(200, JSON.stringify({ok: true}));
  await post("/api/stop");
  await post("/api/config", {config: {client_type: "Official"}, rev: "3"});
  assert.deepEqual(asked[0].init.headers, {"X-MAA-WebUI": "1"}, "POST without a body: no Content-Type");
  assert.equal(asked[0].init.body, undefined);
  assert.deepEqual(asked[1].init.headers, {"X-MAA-WebUI": "1", "Content-Type": "application/json"});
  assert.equal(asked[1].init.method, "POST");
  assert.deepEqual(JSON.parse(asked[1].init.body as string), {config: {client_type: "Official"}, rev: "3"});
  assert.equal(asked[1].init.keepalive, true, "a small body may finish while the page closes");
});

test("the page asks with GET and POST only (SPEC 4.3)", () => {
  const sources = import.meta.glob("../src/**/*.{ts,svelte}", {query: "?raw", eager: true, import: "default"}) as Record<string, string>;
  assert.ok(Object.keys(sources).length > 50, "the page's files are read");
  const others = Object.keys(sources).filter((file) => /["'`](PUT|DELETE|PATCH)["'`]/.test(sources[file]));
  assert.deepEqual(others, []);
});

test("a large body is sent without keepalive (browsers cap it at 64 KiB)", async () => {
  const asked = serve(200, "{}");
  await post("/api/queue", {tasks: [], text: "x".repeat(70000)});
  assert.equal(asked[0].init.keepalive, undefined);
});

test("an empty answer is null", async () => {
  serve(200, null);
  assert.equal(await post("/api/setup-hint", {show: false}), null);
});

test("an error answer: ApiError with status, the server's text, field and body", async () => {
  serve(409, JSON.stringify({error: "the document was changed elsewhere", field: "rev"}));
  const error = await get("/api/queue").catch((failure) => failure);
  assert.ok(error instanceof ApiError);
  assert.equal(error.status, 409);
  assert.equal(error.message, "the document was changed elsewhere");
  assert.equal(error.field, "rev");
  assert.deepEqual(error.body, {error: "the document was changed elsewhere", field: "rev"});
  assert.equal(errorText(error), "the document was changed elsewhere (rev)");

  serve(400, JSON.stringify({error: "rev is wrong", field: "rev", code: "x"}));
  const named = await get("/api/queue").catch((failure) => failure);
  assert.equal(errorText(named), "rev is wrong", "a field the text names already is not added");
  assert.equal(named.body.code, "x");

  serve(502, "<html>bad gateway</html>");
  const html = await get("/api/state").catch((failure) => failure);
  assert.equal(html.message, "HTTP 502");
  assert.equal(html.field, null);
  assert.equal(html.body, null);
});

test("no answer at all: status 0 and the page's own words", async () => {
  initI18n(strings, "zh");
  vi.stubGlobal("fetch", async () => {
    throw new TypeError("Failed to fetch");
  });
  const error = await get("/api/state").catch((failure) => failure);
  assert.ok(error instanceof ApiError);
  assert.equal(error.status, 0);
  assert.equal(error.message, "无法连接到服务器");
  assert.equal(errorText(new Error("boom")), "boom");
  assert.equal(errorText("plain"), "plain");
});
