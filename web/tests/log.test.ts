// Log resume logic without a browser: lines are taken once and in order by `seq`, a new `boot` starts over,
// and the kept history is capped. Also the URL -> view mapping of the router.

import assert from "./assert";
import {test} from "vitest";

import {LogStore, MAX_LINES, SILENT_MS, levelOf, timeOf, zonedTime, type LogLine} from "../src/lib/log";
import {VIEWS, VIEW_PATHS, hasSideColumn, isView, viewHref, viewOfPath} from "../src/lib/router";

function fakeView() {
  const view = {
    pushed: [] as number[],
    resets: 0,
    push(line: LogLine) {
      view.pushed.push(line.seq);
    },
    reset() {
      view.resets += 1;
      view.pushed = [];
    },
  };
  return view;
}

const line = (seq, text = `line ${seq}`) => ({seq, ts: "2026-01-02T03:04:05+00:00", level: "info", text});

test("lines are taken once, in seq order, after the last one seen", () => {
  const store = new LogStore();
  const view = fakeView();
  store.views.add(view);
  store.hello({boot: "a", last_seq: 0});
  for (const seq of [1, 2, 3]) store.add(line(seq));
  // A reconnect that replays lines already seen must not show them twice.
  for (const seq of [2, 3, 4]) store.add(line(seq));
  store.add({seq: "5"});
  store.add(null);
  assert.deepEqual(view.pushed, [1, 2, 3, 4]);
  assert.equal(store.lastSeq, 4);
});

test("same boot on reconnect keeps the log; a new boot clears it and starts from seq 1", () => {
  const store = new LogStore();
  const view = fakeView();
  store.views.add(view);
  store.hello({boot: "a", last_seq: 0});
  for (const seq of [1, 2, 3]) store.add(line(seq));
  store.hello({boot: "a", last_seq: 3});
  assert.equal(view.resets, 0);
  assert.equal(store.lastSeq, 3);

  store.hello({boot: "b", last_seq: 1});
  assert.equal(view.resets, 1);
  assert.equal(store.lastSeq, 0);
  assert.equal(store.lines.length, 0);
  store.add(line(1, "new process"));
  assert.deepEqual(view.pushed, [1]);
  assert.equal(store.boot, "b");
});

test("a hello without boot (older server) changes nothing", () => {
  const store = new LogStore();
  store.add(line(1));
  store.hello({last_seq: 1});
  store.hello(null);
  assert.equal(store.boot, null);
  assert.equal(store.lastSeq, 1);
});

test("kept history is capped", () => {
  const store = new LogStore();
  for (let seq = 1; seq <= MAX_LINES + 50; seq++) store.add(line(seq));
  assert.equal(store.lines.length, MAX_LINES);
  assert.equal(store.lines[0].seq, 51);
});

test("router maps paths to views", () => {
  assert.equal(viewOfPath("/"), "farm"); // a profile's own `/` shows 一键长草 too
  assert.equal(viewOfPath("/farm"), "farm");
  assert.equal(viewOfPath("/niuza"), "niuza");
  assert.equal(viewOfPath("/niuza/"), "niuza");
  assert.equal(viewOfPath("/battle"), "battle");
  assert.equal(viewOfPath("/settings"), "settings");
  assert.equal(viewOfPath("/unknown"), "farm");
  assert.deepEqual(VIEW_PATHS, {farm: "/farm", battle: "/battle", niuza: "/niuza", settings: "/settings"});
});

test("under a prefix the router reads and writes addresses with it", () => {
  assert.equal(viewOfPath("/second/niuza", "/second"), "niuza");
  assert.equal(viewOfPath("/second/settings/", "/second"), "settings");
  assert.equal(viewOfPath("/second", "/second"), "farm");
  assert.equal(viewOfPath("/second/", "/second"), "farm");
  assert.equal(viewOfPath("/secondary/settings", "/second"), "farm", "only the whole first segment is the prefix");
  assert.equal(viewOfPath("/settings", "/second"), "settings");
  assert.equal(viewHref("niuza", "/second"), "/second/niuza");
  assert.equal(viewHref("battle", "/second"), "/second/battle");
  assert.equal(viewOfPath("/second/battle", "/second"), "battle");
  assert.equal(viewHref("farm", ""), "/farm");
});

test("the side column (log, screenshot auto-refresh) is on every view but settings", () => {
  assert.equal(hasSideColumn("farm"), true);
  assert.equal(hasSideColumn("niuza"), true);
  assert.equal(hasSideColumn("battle"), true);
  assert.equal(hasSideColumn(viewOfPath("/niuza")), true);
  assert.equal(hasSideColumn("settings"), false);
  assert.equal(hasSideColumn("unknown"), false);
});

test("a view's name: the four views and nothing else", () => {
  assert.deepEqual(VIEWS, ["farm", "battle", "niuza", "settings"]);
  for (const view of VIEWS) assert.equal(isView(view), true, view);
  for (const other of ["", "Farm", "toString", "constructor", "__proto__", null, undefined, 3]) assert.equal(isView(other), false, String(other));
});

test("a timer's start with the zone of the computer's clock", () => {
  const shown = (ts: unknown) => zonedTime(ts).replace("\u00a0", "_");
  assert.equal(shown("2026-12-28T04:02:00+08:00"), "2026-12-28 04:02_UTC+8", "the zone stays on the line of its time");
  assert.equal(shown("2026-12-28T04:02:00-07:00"), "2026-12-28 04:02_UTC-7", "never moved into the browser's zone");
  assert.equal(shown("2026-12-28T04:02:00+05:30"), "2026-12-28 04:02_UTC+5:30");
  assert.equal(shown("2026-12-28T04:02:00-03:30"), "2026-12-28 04:02_UTC-3:30");
  assert.equal(shown("2026-12-28T04:02:00+00:00"), "2026-12-28 04:02_UTC+0");
  assert.equal(shown("2026-12-28T04:02:00.5Z"), "2026-12-28 04:02_UTC+0");
  assert.equal(shown("2026-12-28T04:02+10:00"), "2026-12-28 04:02_UTC+10");
  assert.equal(shown("2026-12-28 04:02"), "2026-12-28 04:02", "no zone in it: as it came");
  for (const odd of [null, undefined, 5]) assert.equal(zonedTime(odd), "", String(odd));
});

test("a line's time and level as the panel shows them", () => {
  assert.equal(timeOf("2026-12-15T07:03:09+08:00"), "07:03:09");
  assert.equal(timeOf("2026-12-15T07:03:09.123Z"), "07:03:09");
  for (const odd of ["", "07:03:09", null, undefined, 5]) assert.equal(timeOf(odd), "", String(odd));
  for (const level of ["info", "warn", "error", "debug"]) assert.equal(levelOf({seq: 1, level}), level);
  for (const level of [undefined, "", "WARN", "trace"]) assert.equal(levelOf({seq: 1, level}), "info", String(level));
});

test("a stream that has gone silent without an error is opened anew after the last line", () => {
  const opened: any[] = [];
  class FakeSource {
    listeners: Record<string, (event: any) => void> = {};
    closed = false;
    constructor(public url: string) {
      opened.push(this);
    }
    addEventListener(name: string, listener: (event: any) => void) {
      this.listeners[name] = listener;
    }
    close() {
      this.closed = true;
    }
  }
  const before = (globalThis as any).EventSource;
  (globalThis as any).EventSource = FakeSource;
  try {
    const store = new LogStore();
    const seen: boolean[] = [];
    store.statusListeners.add((connected) => seen.push(connected));
    store.connect();
    opened[0].listeners.open({});
    opened[0].listeners.hello({data: JSON.stringify({boot: "a", last_seq: 7})});
    opened[0].listeners.line({data: JSON.stringify(line(7))});
    store.heardAt = 1000;
    store.check(1000 + SILENT_MS);
    assert.equal(opened.length, 1, "not silent for long enough");
    store.check(1001 + SILENT_MS);
    assert.equal(opened.length, 2);
    assert.equal(opened[0].closed, true);
    assert.ok(opened[1].url.includes("after=7") && opened[1].url.includes("boot=a"), opened[1].url);
    opened[1].listeners.open({});
    assert.deepEqual(seen, [true, false, true], "the page catches up, as after a lost connection");
    // A ping counts as a sign of life.
    store.heardAt = 1000;
    opened[1].listeners.ping({data: ""});
    store.check();
    assert.equal(opened.length, 2);
  } finally {
    (globalThis as any).EventSource = before;
  }
});
