// The password of the remote page (SPEC 7): a 401 with the code `login` sends the page and the selector to the login
// page, which comes back to the same address; what the login page says when the password is refused; where it goes
// afterwards; and when 退出登录 is shown.

import {afterEach, test, vi} from "vitest";

import {ApiError, followLogin, get, post, request} from "../src/lib/api";
import {initI18n, t} from "../src/lib/i18n.svelte";
import {isLoginAsked, loginErrorText, loginHref, logoutShown, safeNext} from "../src/lib/login";
import assert from "./assert";
import {strings} from "./catalog";

function serve(status: number, body: unknown) {
  const asked: {path: string; init: RequestInit & {headers: Record<string, string>}}[] = [];
  vi.stubGlobal("fetch", async (path: string, init: RequestInit & {headers: Record<string, string>}) => {
    asked.push({path, init});
    return new Response(body === null ? null : JSON.stringify(body), {status, headers: {"Content-Type": "application/json"}});
  });
  return asked;
}

function at(pathname: string, search = "") {
  const replaced: string[] = [];
  vi.stubGlobal("location", {pathname, search, hash: "", replace: (href: string) => replaced.push(href)});
  return replaced;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

test("only a 401 with the code login asks for the password", () => {
  assert.ok(isLoginAsked(401, {code: "login", error: "log in first"}));
  assert.ok(!isLoginAsked(401, {code: "wrong_password", field: "password"}), "the login's own refusal");
  assert.ok(!isLoginAsked(401, {code: "token"}), "the local settings' token");
  assert.ok(!isLoginAsked(403, {code: "login"}));
  assert.ok(!isLoginAsked(401, null));
  assert.ok(!isLoginAsked(401, "login"));
});

test("the login page comes back to the path and the query, encoded", () => {
  assert.equal(loginHref({pathname: "/zhangsan/settings", search: ""}), "/login?next=%2Fzhangsan%2Fsettings");
  assert.equal(loginHref({pathname: "/", search: "?list"}), "/login?next=%2F%3Flist");
  assert.equal(loginHref({pathname: "/lisi/farm", search: "?lang=en&x=a b"}), "/login?next=%2Flisi%2Ffarm%3Flang%3Den%26x%3Da%20b");
});

test("a request answered 401 login goes to the login once, and still fails as before", async () => {
  initI18n(strings, "zh");
  const replaced = at("/zhangsan/farm", "?lang=en");
  serve(401, {error: "log in first: this page has a password", code: "login"});
  const first = await get("/api/state").catch((failure) => failure);
  assert.ok(first instanceof ApiError);
  assert.equal(first.status, 401);
  assert.equal(first.body.code, "login");
  assert.deepEqual(replaced, ["/login?next=%2Fzhangsan%2Ffarm%3Flang%3Den"]);
  // The selector's own requests go through the same client.
  await post("/api/instances/enabled", {slug: "zhangsan", enabled: false}).catch(() => {});
  assert.ok(followLogin(401, {code: "login"}));
  assert.deepEqual(replaced, ["/login?next=%2Fzhangsan%2Ffarm%3Flang%3Den"], "the page is already on its way");
});

test("other refusals stay where they are", async () => {
  const replaced = at("/zhangsan/settings");
  serve(401, {error: "wrong password", code: "wrong_password", field: "password"});
  await post("/api/login", {password: "x"}).catch(() => {});
  serve(401, {error: "the local settings need the token", code: "token"});
  await request("GET", "/local/api/settings", undefined, {headers: {Authorization: "Bearer x"}}).catch(() => {});
  serve(409, {error: "the profile has a run", code: "login"});
  await get("/api/x").catch(() => {});
  assert.deepEqual(replaced, []);
  assert.ok(!followLogin(500, {code: "login"}));
});

test("root requests keep their path; more headers go along", async () => {
  const asked = serve(200, {password: true, logged_in: true, local: false});
  assert.deepEqual(await request("GET", "/api/session", undefined, {root: true}), {password: true, logged_in: true, local: false});
  await request("POST", "/local/api/settings", {port: 7100}, {headers: {Authorization: "Bearer abc"}});
  assert.equal(asked[0].path, "/api/session");
  assert.deepEqual(asked[0].init.headers, {});
  assert.equal(asked[1].path, "/local/api/settings");
  assert.deepEqual(asked[1].init.headers, {Authorization: "Bearer abc", "X-MAA-WebUI": "1", "Content-Type": "application/json"});
});

test("after the login: a path of this server, else /", () => {
  for (const next of ["/", "/zhangsan/farm", "/?list", "/lisi/settings?lang=en"]) assert.equal(safeNext(next), next);
  for (const next of ["", "//example.test/", "https://example.test/", "/\\example.test", "/login?next=/", "zhangsan", `/${"a".repeat(600)}`, "/a\nb", null, undefined, 5]) assert.equal(safeNext(next), "/", String(next));
});

test("what the login page says to a refusal, in both languages", () => {
  for (const lang of ["zh", "en"] as const) {
    initI18n(strings, lang);
    const words = strings[lang];
    assert.equal(loginErrorText({status: 401, body: {code: "wrong_password"}, message: "wrong password"}, t), words["login.wrong"]);
    assert.equal(loginErrorText({status: 429, body: {code: "too_many", retry_in: 61}, message: "too many"}, t), words["login.too_many"].replace("{minutes}", "2"));
    assert.equal(loginErrorText({status: 429, body: {code: "too_many", retry_in: 900}}, t), words["login.too_many"].replace("{minutes}", "15"));
    assert.equal(loginErrorText({status: 429, body: {code: "too_many", retry_in: 5}}, t), words["login.too_many"].replace("{minutes}", "1"), "at least a minute");
    assert.equal(loginErrorText({status: 429, body: {code: "too_many"}}, t), words["login.too_many"].replace("{minutes}", "1"));
    assert.equal(loginErrorText({status: 0, body: null, message: "x"}, t), words["msg.network_error"]);
    assert.equal(loginErrorText({status: 400, body: {error: "password must be text"}, message: "password must be text"}, t), "password must be text");
  }
});

test("退出登录 only for a browser that had to log in", () => {
  assert.ok(logoutShown({password: true, logged_in: true, local: false}));
  assert.ok(!logoutShown({password: true, logged_in: true, local: true}), "this machine never logs in");
  assert.ok(!logoutShown({password: false, logged_in: true, local: false}), "no password");
  assert.ok(!logoutShown(null));
});

test("the login strings are there in both languages", () => {
  for (const key of ["login.title", "login.text", "login.password", "login.submit", "login.wrong", "login.too_many", "login.logout", "selector.logout", "msg.network_error"]) {
    assert.ok(strings.zh[key] && strings.en[key], key);
  }
  assert.ok(strings.zh["login.too_many"].includes("{minutes}") && strings.en["login.too_many"].includes("{minutes}"));
});
