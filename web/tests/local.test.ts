// The local settings' rules (src/lib/local.ts, src/lib/qr.ts): the token from the address and where it is kept, the
// switch of remote access and the addresses it shows, what each field sends, the wait through a restart, the QR codes,
// and their strings in both languages.

import qrcode from "qrcode-generator";
import {test} from "vitest";

import {TOKEN_KEY, addressWithoutToken, containerNameUsable, containersValue, isLoopbackHost, listText, listValue, nextSettings, optionalText, pageUrl, passwordProblem, portValue, remoteOn, remoteUrls, takeToken, tokenFromHash, waitForRestart} from "../src/lib/local";
import {qrShape} from "../src/lib/qr";
import assert from "./assert";
import {strings} from "./catalog";

const TOKEN = "0123456789abcdef".repeat(4);

function memory(initial: Record<string, string> = {}) {
  const kept: Record<string, string> = {...initial};
  return {kept, getItem: (key: string) => kept[key] ?? null, setItem: (key: string, value: string) => void (kept[key] = value)};
}

test("the token: 64 hex characters in the fragment", () => {
  assert.equal(tokenFromHash(`#token=${TOKEN}`), TOKEN);
  assert.equal(tokenFromHash(`#x=1&token=${TOKEN.toUpperCase()}`), TOKEN.toUpperCase());
  for (const hash of ["", "#", "#token=", `#token=${TOKEN.slice(1)}`, `#token=${TOKEN}0`, `#token=${"g".repeat(64)}`, `#t=${TOKEN}`]) assert.equal(tokenFromHash(hash), null, hash);
  assert.equal(addressWithoutToken({pathname: "/local/", search: "?lang=en", hash: `#token=${TOKEN}`}), "/local/?lang=en");
  assert.equal(addressWithoutToken({pathname: "/local/", search: "", hash: `#token=${TOKEN}&x=1`}), "/local/#x=1");
});

test("the token is kept for the tab and taken out of the address", () => {
  const storage = memory();
  const replaced: string[] = [];
  assert.equal(takeToken({pathname: "/local/", search: "", hash: `#token=${TOKEN}`}, storage, (address) => replaced.push(address)), TOKEN);
  assert.deepEqual(replaced, ["/local/"]);
  assert.equal(storage.kept[TOKEN_KEY], TOKEN);
  // A reload: no fragment any more, the kept token.
  assert.equal(takeToken({pathname: "/local/", search: "", hash: ""}, storage, (address) => replaced.push(address)), TOKEN);
  assert.equal(replaced.length, 1, "nothing to take out");
  // A fragment with something that is no token: out of the address too, and the kept one stays.
  assert.equal(takeToken({pathname: "/local/", search: "", hash: "#token=nope"}, storage, (address) => replaced.push(address)), TOKEN);
  assert.deepEqual(replaced, ["/local/", "/local/"]);
  assert.equal(takeToken({pathname: "/local/", search: "", hash: ""}, memory(), () => {}), null, "none at all");
  assert.equal(takeToken({pathname: "/local/", search: "", hash: ""}, memory({[TOKEN_KEY]: "short"}), () => {}), null);
  const refusing = {getItem: () => { throw new Error("denied"); }, setItem: () => { throw new Error("denied"); }};
  assert.equal(takeToken({pathname: "/local/", search: "", hash: `#token=${TOKEN}`}, refusing, () => {}), TOKEN, "without storage it lasts as long as the page");
  assert.equal(takeToken({pathname: "/local/", search: "", hash: ""}, refusing, () => {}), null);
});

test("remote access: on for any host but this machine's own", () => {
  for (const host of ["127.0.0.1", "127.1.2.3", "localhost", "LOCALHOST", "::1", "[::1]"]) assert.ok(isLoopbackHost(host), host);
  for (const host of ["0.0.0.0", "192.0.2.4", "::", "maa.test", "", null]) assert.ok(!isLoopbackHost(host), String(host));
  assert.ok(remoteOn({host: "0.0.0.0"}));
  assert.ok(remoteOn({host: "192.0.2.4"}));
  assert.ok(!remoteOn({host: "127.0.0.1"}));
  assert.ok(!remoteOn({}), "no host: 127.0.0.1");
  assert.ok(!remoteOn(null));
});

test("the addresses other devices open", () => {
  assert.equal(pageUrl("192.0.2.4", 6001), "http://192.0.2.4:6001/");
  assert.equal(pageUrl("fd00::4", 7100), "http://[fd00::4]:7100/");
  assert.deepEqual(remoteUrls({host: "0.0.0.0"}, ["192.0.2.4", "198.51.100.7", "", 5], 6001), ["http://192.0.2.4:6001/", "http://198.51.100.7:6001/"]);
  assert.deepEqual(remoteUrls({host: "192.0.2.4"}, ["192.0.2.4", "198.51.100.7"], 6001), ["http://192.0.2.4:6001/"], "listening on one address: that one");
  assert.deepEqual(remoteUrls({host: "127.0.0.1"}, ["192.0.2.4"], 6001), [], "off");
  assert.deepEqual(remoteUrls({host: "0.0.0.0"}, null, 6001), []);
});

test("fields: the port, texts, lists, the password typed twice", () => {
  assert.equal(portValue("7100"), 7100);
  assert.equal(portValue(" 1024 "), 1024);
  assert.equal(portValue("65535"), 65535);
  for (const text of ["", "80", "1023", "65536", "70000", "7100.5", "71a", "-7100", "007100x"]) assert.equal(portValue(text), null, text);
  assert.equal(optionalText("  /usr/bin/docker "), "/usr/bin/docker");
  assert.equal(optionalText("   "), null);
  assert.equal(listText(["maa.test:6001", "nas.test:6001"]), "maa.test:6001\nnas.test:6001");
  assert.equal(listText(null), "");
  assert.deepEqual(listValue("maa.test:6001\n\n nas.test:6001, other.test:80 "), ["maa.test:6001", "nas.test:6001", "other.test:80"]);
  assert.equal(listValue(" \n "), null, "empty: the default");
  assert.equal(passwordProblem("secret1", "secret1"), "");
  assert.equal(passwordProblem("abc", "abc"), "length");
  assert.equal(passwordProblem("密码四个", "密码四个"), "", "characters, not bytes");
  assert.equal(passwordProblem("x".repeat(257), "x".repeat(257)), "length");
  assert.equal(passwordProblem("secret1", "secret2"), "mismatch");
});

test("containers: one field per profile, removed profiles kept, nothing left is null", () => {
  assert.deepEqual(containersValue({zhangsan: " redroid-a ", lisi: ""}, {lisi: "old", wangwu: "kept"}), {wangwu: "kept", zhangsan: "redroid-a"});
  assert.equal(containersValue({zhangsan: "", lisi: " "}, {}), null);
  assert.equal(containersValue({zhangsan: ""}, {zhangsan: "gone"}), null);
  assert.deepEqual(containersValue({zhangsan: "a1"}, null), {zhangsan: "a1"});
});

test("container names as the server takes them, checked at their field first", () => {
  for (const name of ["", "  ", "ab", "redroid-a", "Redroid_2.x", "a".repeat(128)]) assert.ok(containerNameUsable(name), name);
  for (const name of ["x", "-redroid", ".a", "red roid", "redroid/a", "容器", "a".repeat(129)]) assert.ok(!containerNameUsable(name), name);
});

test("the settings after a change: the answer's, the shown ones it lacks, a key sent as null gone", () => {
  const previous = {host: "127.0.0.1", port: 7311, docker: "docker", main: "zhangsan"};
  assert.deepEqual(nextSettings(previous, {main: "lisi"}, {port: 7311, main: "lisi"}), {host: "127.0.0.1", port: 7311, docker: "docker", main: "lisi"});
  assert.deepEqual(nextSettings(previous, {docker: null}, {port: 7311}), {host: "127.0.0.1", port: 7311, main: "zhangsan"});
  assert.deepEqual(nextSettings(previous, {host: "0.0.0.0"}, null), {host: "0.0.0.0", port: 7311, docker: "docker", main: "zhangsan"}, "no answer to go by");
});

test("a restart: the server has to go away first, then answer again", async () => {
  let clock = 0;
  const sleep = async (ms: number) => void (clock += ms);
  const now = () => clock;
  const answers = (pattern: boolean[]) => {
    let index = 0;
    return async () => {
      const up = pattern[Math.min(index, pattern.length - 1)];
      index += 1;
      if (!up) throw new Error("no answer");
      return {};
    };
  };
  // Up while it ends its work, down, up again.
  let asked = answers([true, true, false, false, true]);
  assert.equal(await waitForRestart(asked, {sleep, now, every: 500}), true);
  assert.equal(clock, 2000);
  // Back before it was ever seen away: an answer counts once `downWithin` has passed.
  clock = 0;
  asked = answers([true]);
  assert.equal(await waitForRestart(asked, {sleep, now, every: 500, downWithin: 4000}), true);
  assert.equal(clock, 4000);
  // Never back.
  clock = 0;
  asked = answers([false]);
  assert.equal(await waitForRestart(asked, {sleep, now, every: 500, upWithin: 30000}), false);
  assert.equal(clock, 30000);
});

test("a QR code: the finder patterns at three corners, one run of modules per rectangle", () => {
  const {size, path} = qrShape("http://192.0.2.4:6001/");
  assert.equal((size - 17) % 4, 0, "21, 25, 29, … modules");
  assert.ok(size >= 25 && size <= 33, String(size));
  const runs = [...path.matchAll(/M(\d+) (\d+)h(\d+)v1h-(\d+)z/g)].map((match) => match.slice(1).map(Number));
  assert.equal(runs.map((run) => `M${run[0]} ${run[1]}h${run[2]}v1h-${run[3]}z`).join(""), path, "nothing but runs");
  assert.ok(runs.every(([, , width, back]) => width === back && width > 0));
  const dark = (x: number, y: number) => runs.some(([column, row, width]) => row === y && x >= column && x < column + width);
  // Each finder pattern: a 7×7 ring with a 3×3 centre, its separator light.
  for (const [left, top] of [[0, 0], [size - 7, 0], [0, size - 7]]) {
    for (let index = 0; index < 7; index += 1) {
      assert.ok(dark(left + index, top) && dark(left + index, top + 6) && dark(left, top + index) && dark(left + 6, top + index), `ring at ${left},${top}`);
    }
    assert.ok(!dark(left + 1, top + 1) && dark(left + 3, top + 3) && dark(left + 2, top + 2) && dark(left + 4, top + 4), `centre at ${left},${top}`);
  }
  assert.ok(!dark(7, 0) && !dark(0, 7) && !dark(size - 8, 0), "separators");
  // Module by module, the drawing is the encoder's matrix.
  const code = qrcode(0, "M");
  code.addData("http://192.0.2.4:6001/", "Byte");
  code.make();
  assert.equal(code.getModuleCount(), size);
  const differ: string[] = [];
  for (let row = 0; row < size; row += 1) for (let column = 0; column < size; column += 1) if (dark(column, row) !== code.isDark(row, column)) differ.push(`${column},${row}`);
  assert.deepEqual(differ, []);
  assert.deepEqual(qrShape("http://192.0.2.4:6001/"), {size, path}, "the same text, the same code");
  assert.notEqual(qrShape("http://192.0.2.5:6001/").path, path);
});

test("every local.* string is there in both languages, with the same placeholders", () => {
  const keys = (lang: "zh" | "en") => Object.keys(strings[lang]).filter((key) => key.startsWith("local.") || key.startsWith("selector.welcome."));
  assert.deepEqual(keys("zh"), keys("en"));
  assert.ok(keys("zh").length > 50);
  const holes = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
  for (const key of keys("zh")) assert.deepEqual(holes(strings.zh[key]), holes(strings.en[key]), key);
});

test("the strings the local page uses are in the catalog", async () => {
  const sources = import.meta.glob("../src/{local.ts,components/local/*.svelte}", {query: "?raw", eager: true, import: "default"}) as Record<string, string>;
  assert.ok(Object.keys(sources).length >= 7, "the sources were found");
  const used = new Set<string>();
  for (const text of Object.values(sources)) for (const match of text.matchAll(/["`](local\.[a-z_.]+)["`]/g)) used.add(match[1]);
  // Keys built from parts: local.<section>.title, local.password.<problem>, local.<save state>, local.commands.<program>.
  for (const key of ["remote", "password", "port", "profiles", "commands", "advanced"]) used.add(`local.${key}.title`);
  for (const key of ["length", "mismatch"]) used.add(`local.password.${key}`);
  for (const key of ["saving", "saved", "failed"]) used.add(`local.${key}`);
  for (const key of ["docker", "waydroid", "systemd_run"]) used.add(`local.commands.${key}`);
  for (const key of ["activity_url", "copilot_url"]) used.add(`local.advanced.${key}`);
  const missing = [...used].filter((key) => !key.endsWith(".") && !(strings.zh[key] && strings.en[key]));
  assert.deepEqual(missing, []);
});
